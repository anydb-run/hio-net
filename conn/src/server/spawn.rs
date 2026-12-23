//! Session task spawning and completion publication for one core server.

use core::marker::PhantomData;
use std::rc::Rc;

use hio_exec::{JoinHandle, timeout, try_spawn_local_in};
use hio_sync::AbortToken;
use hio_trait::{IdlePollDriver, NetExtDriver, UdsDriver};

use super::{
  CoreEvent, CoreHook, CoreServer, DRAIN_TIMEOUT, HandshakePermit, ProtocolServer,
  SHUTDOWN_IDLE_TIMEOUT, SessionCtx, SessionEnd, run_conn, run_raw,
  sched::{BACKGROUND_GROUP, OLTP_GROUP},
  task::{park_to_resumed, pinned},
};
use crate::{
  idle::{IdleParkReq, ResumedConn},
  stream::RawConn,
};

impl<D, H, K> CoreServer<D, H, K>
where
  D: IdlePollDriver + UdsDriver + NetExtDriver + 'static,
  H: ProtocolServer<D> + 'static,
  K: CoreHook<D, H>,
  H::Conn: 'static,
  H::Idle: 'static,
{
  /// Spawns the task that negotiates and runs one accepted transport.
  pub(super) async fn spawn_raw(
    &mut self,
    raw: RawConn<D>,
    permit: HandshakePermit,
    shutdown: AbortToken,
    handshake: AbortToken,
  ) {
    let Ok(accept_guard) = self.accept_gate.enter_owned() else {
      return;
    };
    drop(accept_guard);
    let Ok(guard) = self.gate.enter_owned() else {
      return;
    };
    let id = self.alloc_id();
    let Ok(lease) = self.hook.conn_accept(id) else {
      return;
    };
    self.live_lease_li.insert(id, lease);
    let handler = Rc::clone(&self.handler);
    let hook = Rc::clone(&self.hook);
    let event_tx = self.event_tx.clone();
    let delay = self.cfg.idle_park_delay;
    if let Err(err) = try_spawn_local_in(OLTP_GROUP, async move {
      let _guard = guard;
      let ctx = SessionCtx {
        handler: handler.as_ref(),
        hook: hook.as_ref(),
        idle_park_delay: delay,
        marker: PhantomData,
      };
      let end = run_raw(ctx, raw, id, shutdown, handshake, permit).await;
      let _ = event_tx.send(CoreEvent::Done(end)).await;
    }) {
      log::debug!("hio_conn: failed to spawn session task for {id}: {err}");
      self.close_id(id).await;
    }
  }

  /// Spawns the task that reattaches and runs one unparked session.
  pub(super) async fn spawn_resume(&mut self, resumed: ResumedConn<D, H::Idle>) {
    let id = resumed.id;
    let token = if resumed.abort.is_aborted() {
      resumed.abort.clone()
    } else {
      self.shutdown_abort.token()
    };
    let Ok(guard) = self.gate.enter_owned() else {
      self.close_id(id).await;
      return;
    };
    let handler = Rc::clone(&self.handler);
    let hook = Rc::clone(&self.hook);
    let event_tx = self.event_tx.clone();
    let delay = self.cfg.idle_park_delay;
    if let Err(err) = try_spawn_local_in(OLTP_GROUP, async move {
      let _guard = guard;
      let ctx = SessionCtx {
        handler: handler.as_ref(),
        hook: hook.as_ref(),
        idle_park_delay: delay,
        marker: PhantomData,
      };
      let resume_token = token.clone();
      let end = match pinned(|| handler.resume(resumed, resume_token)).await {
        Ok(mut conn) => {
          ctx.hook.conn_resumed(id, &mut conn);
          run_conn(ctx, conn, id, token).await
        }
        Err(err) => {
          log::debug!("hio_conn: idle resume failed: {err:?}");
          SessionEnd::Closed(id)
        }
      };
      let _ = event_tx.send(CoreEvent::Done(end)).await;
    }) {
      log::debug!("hio_conn: failed to spawn resumed session task for {id}: {err}");
      self.close_id(id).await;
    }
  }

  /// Spawns the task that reports one parked idle timeout and closes it.
  pub(super) async fn spawn_idle_timeout(&mut self, expired: ResumedConn<D, H::Idle>) {
    let id = expired.id;
    let Ok(guard) = self.gate.enter_owned() else {
      self.close_id(id).await;
      return;
    };
    let hook = Rc::clone(&self.hook);
    let event_tx = self.event_tx.clone();
    if let Err(err) = try_spawn_local_in(BACKGROUND_GROUP, async move {
      let _guard = guard;
      if timeout(DRAIN_TIMEOUT, pinned(|| hook.idle_timeout(expired)))
        .await
        .is_err()
      {
        log::debug!("hio_conn: idle timeout diagnostic for {id} timed out");
      }
      let _ = event_tx.send(CoreEvent::Done(SessionEnd::Closed(id))).await;
    }) {
      log::debug!("hio_conn: failed to spawn idle timeout task for {id}: {err}");
      self.close_id(id).await;
    }
  }

  /// Spawns the task that reports one shutdown diagnostic on an unparked connection.
  pub(super) fn spawn_shutdown_idle(
    &mut self,
    resumed: ResumedConn<D, H::Idle>,
  ) -> Option<JoinHandle<()>> {
    let id = resumed.id;
    let Ok(guard) = self.gate.enter_owned() else {
      return None;
    };
    let hook = Rc::clone(&self.hook);
    let event_tx = self.event_tx.clone();
    try_spawn_local_in(BACKGROUND_GROUP, async move {
      let _guard = guard;
      if timeout(
        SHUTDOWN_IDLE_TIMEOUT,
        pinned(|| hook.shutdown_idle(resumed)),
      )
      .await
      .is_err()
      {
        log::debug!("hio_conn: shutdown diagnostic timed out for {id}");
      }
      let _ = event_tx.send(CoreEvent::Done(SessionEnd::Closed(id))).await;
    })
    .map_err(|err| {
      log::debug!("hio_conn: failed to spawn shutdown diagnostic for {id}: {err}");
    })
    .ok()
  }

  /// Parks one dehydrated transport unless shutdown already began.
  pub(super) async fn park_session(&mut self, id: u64, park: IdleParkReq<D, H::Idle>) {
    if self.stop.hit() {
      let resumed = park_to_resumed(id, park);
      if timeout(
        SHUTDOWN_IDLE_TIMEOUT,
        pinned(|| self.hook.shutdown_idle(resumed)),
      )
      .await
      .is_err()
      {
        log::debug!("hio_conn: shutdown diagnostic for {id} timed out");
      }
      self.close_id(id).await;
      return;
    }
    if let Err(err) = self.idle.park_settled(id, park).await {
      log::debug!("hio_conn: idle park failed: {err:?}");
      self.close_id(id).await;
    }
  }
}
