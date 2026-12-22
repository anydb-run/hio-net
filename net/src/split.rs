//! Socket guards and split-half infrastructure shared by the stream protocols.
//!
//! A split stream hands out either a [`BorrowedHalf`], which names the core and
//! the registered handle of the stream it was split from, or an [`OwnedHalf`],
//! which keeps one share of the [`SockDropGuard`] and closes the handle once the
//! last share is dropped. Both views forward the driver bridge and the offload
//! view, so a protocol layer only adds its own read or write path.

use alloc::rc::Rc;
use core::{
  error::Error,
  fmt::{Debug, Display, Formatter, Result as FmtResult},
};

use hio_trait::{AsDriverSock, AsKtlsFd, IoResult, KtlsKey, NetDriver};

use crate::{NetCore, OwnedSock};

/// Generates the four half types of one stream protocol.
///
/// The borrowed halves carry a [`BorrowedHalf`] and, when `extra` is given,
/// one mutable reference to the protocol state that travels with the read
/// direction. The owning halves carry the shared [`SockDropGuard`] and, for the
/// read direction, the same state owned by a `RefCell` so the shared-reference
/// implementations can reach it.
///
/// The protocol supplies the read and write bodies as inherent methods and the
/// expression that rebuilds its stream from the reunited payload. Every other
/// part of the skeleton, including `reunite` and the trait forwarding, is
/// emitted here once.
///
/// The invoking crate must depend on `hio_net` under that name and name its
/// driver bound, stream type, read/write bodies and rebuild expression.
#[doc(hidden)]
#[macro_export]
macro_rules! stream_halves {
  (
    driver = $d:ident : $bound:path;
    stream = $stream:ident;
    into = $into:expr;
    $(extra = $extra:ident : $extra_ty:ty;)?
    $(ktls = $ktls:ident;)?
    read = $read:ident / $read_shared:ident;
    $(read_vec = $read_vec:ident / $read_vec_shared:ident;)?
    write = $write:ident / $write_shared:ident;
    $(write_vec = $write_vec:ident / $write_vec_shared:ident;)?
  ) => {
    /// Borrowed read half.
    pub struct ReadHalf<'a, $d: $bound> {
      /// Shared view of the core and the registered handle.
      half: $crate::BorrowedHalf<'a, $d>,
      $(
        /// Read-direction state borrowed from the stream.
        $extra: &'a mut $extra_ty,
      )?
    }

    impl<'a, $d: $bound> ReadHalf<'a, $d> {
      /// Builds a read half over the given stream parts.
      #[inline]
      pub(crate) fn new(
        core: &'a $crate::NetCore<$d>,
        sock: &'a $d::Sock
        $(, $extra: &'a mut $extra_ty)?
      ) -> Self {
        Self {
          half: $crate::BorrowedHalf::new(core, sock),
          $($extra,)?
        }
      }
    }

    /// Borrowed write half.
    pub struct WriteHalf<'a, $d: $bound> {
      /// Shared view of the core and the registered handle.
      half: $crate::BorrowedHalf<'a, $d>,
    }

    impl<'a, $d: $bound> WriteHalf<'a, $d> {
      /// Builds a write half over the given stream parts.
      #[inline]
      pub(crate) fn new(core: &'a $crate::NetCore<$d>, sock: &'a $d::Sock) -> Self {
        Self {
          half: $crate::BorrowedHalf::new(core, sock),
        }
      }
    }

    /// Owning read half.
    pub struct OwnedReadHalf<$d: $bound> {
      $(
        /// Read-direction state moved out of the stream; declared before the
        /// handle so the state leaves before the last share can release the
        /// core that owns its pool.
        $extra: core::cell::RefCell<$extra_ty>,
      )?
      /// Shared handle that closes when the last half drops.
      half: $crate::OwnedHalf<$d>,
    }

    impl<$d: $bound> OwnedReadHalf<$d> {
      /// Builds a read half over a shared guard.
      #[inline]
      pub(crate) fn new(
        guard: Rc<$crate::SockDropGuard<$d>>
        $(, $extra: $extra_ty)?
      ) -> Self {
        Self {
          $($extra: core::cell::RefCell::new($extra),)?
          half: $crate::OwnedHalf::new(guard),
        }
      }

      /// Rejoins this half with the write half of the same stream.
      ///
      /// # Errors
      ///
      /// Returns [`ReuniteError`] with both halves intact when they came from
      /// different streams.
      #[expect(
        clippy::type_complexity,
        reason = "the error keeps both halves so a mismatch loses neither side"
      )]
      pub fn reunite(
        self,
        wr: OwnedWriteHalf<$d>,
      ) -> Result<$stream<$d>, $crate::ReuniteError<OwnedReadHalf<$d>, OwnedWriteHalf<$d>>>
      {
        let Self { half: rd $(, $extra)? } = self;
        let OwnedWriteHalf { half: wr } = wr;
        match $crate::OwnedHalf::reunite(rd, wr) {
          Ok($crate::Reunited { core, sock }) => {
            Ok(($into)(core, sock $(, $extra.into_inner())?))
          }
          Err((rd, wr)) => Err($crate::ReuniteError {
            rd: OwnedReadHalf { half: rd $(, $extra)? },
            wr: OwnedWriteHalf { half: wr },
          }),
        }
      }
    }

    /// Owning write half.
    pub struct OwnedWriteHalf<$d: $bound> {
      /// Shared handle that closes when the last half drops.
      half: $crate::OwnedHalf<$d>,
    }

    impl<$d: $bound> OwnedWriteHalf<$d> {
      /// Builds a write half over a shared guard.
      #[inline]
      pub(crate) fn new(guard: Rc<$crate::SockDropGuard<$d>>) -> Self {
        Self {
          half: $crate::OwnedHalf::new(guard),
        }
      }
    }

    $crate::forward_half!($d, ReadHalf<'_, $d>, $bound, half $(, $ktls)?);
    $crate::forward_half!($d, WriteHalf<'_, $d>, $bound, half $(, $ktls)?);
    $crate::forward_half!($d, OwnedReadHalf<$d>, $bound, half $(, $ktls)?);
    $crate::forward_half!($d, OwnedWriteHalf<$d>, $bound, half $(, $ktls)?);

    $crate::read_half_impl! {
      driver = $d: $bound;
      ReadHalf<'_, $d> => $read,
      OwnedReadHalf<$d> => $read_shared,
      &OwnedReadHalf<$d> => $read_shared,
    }

    $(
      $crate::read_vec_half_impl! {
        driver = $d: $bound;
        ReadHalf<'_, $d> => $read_vec,
        OwnedReadHalf<$d> => $read_vec_shared,
        &OwnedReadHalf<$d> => $read_vec_shared,
      }
    )?

    $crate::write_half_impl! {
      driver = $d: $bound;
      WriteHalf<'_, $d> => $write, WriteHalf,
      OwnedWriteHalf<$d> => $write_shared, OwnedWriteHalf,
      &OwnedWriteHalf<$d> => $write_shared, OwnedWriteHalf,
    }

    $(
      $crate::write_vec_half_impl! {
        driver = $d: $bound;
        WriteHalf<'_, $d> => $write_vec,
        OwnedWriteHalf<$d> => $write_vec_shared,
        &OwnedWriteHalf<$d> => $write_vec_shared,
      }
    )?
  };
}

/// Implements the driver bridge of a split half by delegating to its field.
///
/// A protocol crate names the half's driver type parameter, the half type, its
/// driver bound and the field that holds the shared [`BorrowedHalf`] or
/// [`OwnedHalf`]. The `ktls` arm also forwards the offload view, which keeps the
/// four half types of a protocol from repeating the same four forwarding
/// methods.
///
/// The expansion resolves these names at the call site, so the invoking module
/// must have `Rc` and `AsDriverSock` in scope; the `ktls` arm additionally needs
/// `AsKtlsFd`, `KtlsKey` and `IoResult`.
#[doc(hidden)]
#[macro_export]
macro_rules! forward_half {
  ($d:ident, $ty:ty, $bound:path, $field:ident) => {
    impl<$d: $bound> AsDriverSock<$d> for $ty {
      #[inline]
      fn driver(&self) -> &Rc<$d> {
        self.$field.core().driver_rc()
      }

      #[inline]
      fn driver_sock(&self) -> &$d::Sock {
        self.$field.sock()
      }
    }
  };
  ($d:ident, $ty:ty, $bound:path, $field:ident, ktls) => {
    $crate::forward_half!($d, $ty, $bound, $field);

    impl<$d: $bound> AsKtlsFd for $ty
    where
      $d::Sock: AsKtlsFd,
    {
      #[inline]
      fn ktls_supported(&self) -> bool {
        AsKtlsFd::ktls_supported(self.$field.sock())
      }

      #[inline]
      fn ktls_raw_fd(&self) -> Option<i32> {
        AsKtlsFd::ktls_raw_fd(self.$field.sock())
      }

      #[inline]
      fn install_ktls(&self, tx: &KtlsKey, rx: &KtlsKey) -> IoResult<()> {
        AsKtlsFd::install_ktls(self.$field.sock(), tx, rx)
      }

      #[inline]
      fn ktls_consume_close_notify(&self) -> bool {
        AsKtlsFd::ktls_consume_close_notify(self.$field.sock())
      }
    }
  };
}

/// Implements the rent read trait of one or more read halves.
///
/// Each listed type forwards [`AsyncReadRent::read`] to the inherent body named
/// after `=>`, so a protocol keeps its own receive path while the forwarding is
/// written once for the borrowed half, the owning half and its shared-reference
/// view. A protocol that also supports vectored reads adds
/// [`read_vec_half_impl`].
///
/// The bodies must not carry the trait method's name (`read = read` would
/// recurse). The invoking module must have `AsyncReadRent`, `BufResult` and
/// `IoBufMut` in scope.
///
/// [`stream_halves!`] generates `reunite` for the protocol: the invoking module
/// passes the expression that rebuilds the stream, so the owning halves move
/// protocol state such as the TCP receive window back by their declaration
/// order. Release order is fixed by the same rule: `extra` is declared before
/// `half`, so the window block drops before the shared guard.
#[doc(hidden)]
#[macro_export]
macro_rules! read_half_impl {
  (
    driver = $d:ident : $bound:path;
    $( $ty:ty => $read:ident ),+ $(,)?
  ) => {
    $(
      impl<$d: $bound> AsyncReadRent for $ty {
        async fn read<B: IoBufMut>(&mut self, buf: B) -> BufResult<usize, B> {
          self.$read(buf).await
        }
      }
    )+
  };
}

/// Implements the vectored read trait of one or more read halves.
///
/// Each listed type forwards [`AsyncReadRentVec::read_vec`] to the inherent body
/// named after `=>`. Only a protocol whose transport contract includes
/// scatter/gather invokes this macro; the invoking module must have
/// `AsyncReadRentVec`, `BufResult` and `IoVecBufMut` in scope.
#[doc(hidden)]
#[macro_export]
macro_rules! read_vec_half_impl {
  (
    driver = $d:ident : $bound:path;
    $( $ty:ty => $read_vec:ident ),+ $(,)?
  ) => {
    $(
      impl<$d: $bound> AsyncReadRentVec for $ty {
        async fn read_vec<B: IoVecBufMut>(&mut self, buf: B) -> BufResult<usize, B> {
          self.$read_vec(buf).await
        }
      }
    )+
  };
}

/// Implements the rent write trait of one or more write halves.
///
/// Each listed type forwards [`AsyncWriteRent::write`] to its inherent body and
/// maps the trait `shutdown` onto the inherent `shutdown(how)` of the type named
/// last in its entry. `flush` is a no-op because a socket keeps no user-space
/// buffer, so every send reaches the transport directly. A protocol that also
/// supports vectored writes adds [`write_vec_half_impl`].
///
/// The invoking module must have `AsyncWriteRent`, `BufResult`, `IoBuf`,
/// `IoResult` and `Shutdown` in scope.
#[doc(hidden)]
#[macro_export]
macro_rules! write_half_impl {
  (
    driver = $d:ident : $bound:path;
    $( $ty:ty => $write:ident, $shutdown:ident ),+ $(,)?
  ) => {
    $(
      impl<$d: $bound> AsyncWriteRent for $ty {
        async fn write<B: IoBuf>(&mut self, buf: B) -> BufResult<usize, B> {
          self.$write(buf).await
        }

        async fn flush(&mut self) -> IoResult<()> {
          Ok(())
        }

        async fn shutdown(&mut self) -> IoResult<()> {
          $shutdown::shutdown(self, Shutdown::Write).await
        }
      }
    )+
  };
}

/// Implements the vectored write trait of one or more write halves.
///
/// Each listed type forwards [`AsyncWriteRentVec::write_vec`] to the inherent
/// body named after `=>`. Only a protocol whose transport contract includes
/// scatter/gather invokes this macro; the invoking module must have
/// `AsyncWriteRentVec`, `BufResult` and `IoVecBuf` in scope.
#[doc(hidden)]
#[macro_export]
macro_rules! write_vec_half_impl {
  (
    driver = $d:ident : $bound:path;
    $( $ty:ty => $write_vec:ident ),+ $(,)?
  ) => {
    $(
      impl<$d: $bound> AsyncWriteRentVec for $ty {
        async fn write_vec<B: IoVecBuf>(&mut self, buf: B) -> BufResult<usize, B> {
          self.$write_vec(buf).await
        }
      }
    )+
  };
}

/// Message of a reunion between halves of different streams.
const TXT_REUNITE: &str = "socket halves belong to different streams and cannot be reunited";

/// Owning guard that closes a handle once the last half is dropped.
pub struct SockDropGuard<D: NetDriver> {
  /// Owned handle; its destructor closes the descriptor with the last share.
  inner: OwnedSock<D>,
}

impl<D: NetDriver> SockDropGuard<D> {
  /// Takes ownership of `sock` and the core that drives it.
  #[inline]
  pub fn new(core: NetCore<D>, sock: D::Sock) -> Self {
    Self {
      inner: OwnedSock::new(core, sock),
    }
  }

  /// Wraps `core` and `sock` in one guard with a share for each half.
  ///
  /// The two shares are handed to the read and the write half, and they are
  /// the only owners of the guard, so [`SockDropGuard::reunite_pair`] can take
  /// the payload back once both are joined.
  #[inline]
  pub fn split_pair(core: NetCore<D>, sock: D::Sock) -> (Rc<Self>, Rc<Self>) {
    let rd = Rc::new(Self::new(core, sock));
    let wr = Rc::clone(&rd);
    (rd, wr)
  }

  /// Takes the core and handle back from the two shares of one guard.
  ///
  /// The shares must come from one [`SockDropGuard::split_pair`] call. Every
  /// failure hands both shares back untouched, so the caller can rebuild both
  /// halves and report the mismatch: shares of two different guards fail the
  /// pointer check, and an external strong `Rc` clone of either share keeps the
  /// guard alive.
  #[expect(
    clippy::type_complexity,
    reason = "the error keeps both shares so a mismatch loses neither side"
  )]
  pub fn reunite_pair(rd: Rc<Self>, wr: Rc<Self>) -> Result<Reunited<D>, (Rc<Self>, Rc<Self>)> {
    if !Rc::ptr_eq(&rd, &wr) {
      return Err((rd, wr));
    }
    // Dropping the write share leaves the read share as the last owner unless
    // an external clone exists; `try_unwrap` reports that case instead of
    // touching a live payload through another share.
    drop(wr);
    match Rc::try_unwrap(rd) {
      Ok(guard) => Ok(guard.into_parts()),
      Err(rd) => Err((Rc::clone(&rd), rd)),
    }
  }

  /// Driver and pools of the owning core.
  #[inline]
  pub fn core(&self) -> &NetCore<D> {
    self.inner.core()
  }

  /// Registered handle.
  #[inline]
  pub fn sock(&self) -> &D::Sock {
    self.inner.sock()
  }

  /// Consumes the guard and returns its live payload.
  #[inline]
  pub fn into_parts(self) -> Reunited<D> {
    let (core, sock) = self.inner.into_parts();
    Reunited { core, sock }
  }
}

/// Forwards the driver bridge to the owned handle.
impl<D: NetDriver> AsDriverSock<D> for SockDropGuard<D> {
  #[inline]
  fn driver(&self) -> &Rc<D> {
    self.inner.driver()
  }

  #[inline]
  fn driver_sock(&self) -> &D::Sock {
    self.inner.sock()
  }
}

/// Forwards the offload view to the owned handle.
impl<D: NetDriver> AsKtlsFd for SockDropGuard<D>
where
  D::Sock: AsKtlsFd,
{
  #[inline]
  fn ktls_supported(&self) -> bool {
    self.inner.ktls_supported()
  }

  #[inline]
  fn ktls_raw_fd(&self) -> Option<i32> {
    self.inner.ktls_raw_fd()
  }

  #[inline]
  fn install_ktls(&self, tx: &KtlsKey, rx: &KtlsKey) -> IoResult<()> {
    self.inner.install_ktls(tx, rx)
  }

  #[inline]
  fn ktls_consume_close_notify(&self) -> bool {
    self.inner.ktls_consume_close_notify()
  }
}

/// Borrowed view of one half of a split stream.
///
/// The view names the core and the registered handle of the stream it was split
/// from, so splitting borrows without allocating and without touching a
/// reference count. A protocol layer wraps it and adds its own read or write
/// path; the driver bridge and the offload view are shared here.
pub struct BorrowedHalf<'a, D: NetDriver> {
  /// Driver and pools of the owning core.
  core: &'a NetCore<D>,
  /// Registered handle shared with the other half.
  sock: &'a D::Sock,
}

impl<'a, D: NetDriver> BorrowedHalf<'a, D> {
  /// Builds a borrowed half over one stream's parts.
  #[inline]
  pub fn new(core: &'a NetCore<D>, sock: &'a D::Sock) -> Self {
    Self { core, sock }
  }

  /// Driver and pools of the owning core.
  #[inline]
  pub fn core(&self) -> &'a NetCore<D> {
    self.core
  }

  /// Registered handle shared with the other half.
  #[inline]
  pub fn sock(&self) -> &'a D::Sock {
    self.sock
  }
}

/// Forwards the driver bridge to the borrowed stream parts.
impl<D: NetDriver> AsDriverSock<D> for BorrowedHalf<'_, D> {
  #[inline]
  fn driver(&self) -> &Rc<D> {
    self.core.driver_rc()
  }

  #[inline]
  fn driver_sock(&self) -> &D::Sock {
    self.sock
  }
}

/// Forwards the offload view to the borrowed handle.
impl<D: NetDriver> AsKtlsFd for BorrowedHalf<'_, D>
where
  D::Sock: AsKtlsFd,
{
  #[inline]
  fn ktls_supported(&self) -> bool {
    self.sock.ktls_supported()
  }

  #[inline]
  fn ktls_raw_fd(&self) -> Option<i32> {
    self.sock.ktls_raw_fd()
  }

  #[inline]
  fn install_ktls(&self, tx: &KtlsKey, rx: &KtlsKey) -> IoResult<()> {
    self.sock.install_ktls(tx, rx)
  }

  #[inline]
  fn ktls_consume_close_notify(&self) -> bool {
    self.sock.ktls_consume_close_notify()
  }
}

/// Owning share of one half of a split stream.
///
/// The share keeps the guard alive, so the handle stays open while either half
/// is reachable and is released once the last share drops.
pub struct OwnedHalf<D: NetDriver> {
  /// Shared handle that closes when the last half drops.
  guard: Rc<SockDropGuard<D>>,
}

impl<D: NetDriver> OwnedHalf<D> {
  /// Builds an owning half over one share of a split guard.
  #[inline]
  pub fn new(guard: Rc<SockDropGuard<D>>) -> Self {
    Self { guard }
  }

  /// Driver and pools of the owning core.
  #[inline]
  pub fn core(&self) -> &NetCore<D> {
    self.guard.core()
  }

  /// Registered handle shared with the other half.
  #[inline]
  pub fn sock(&self) -> &D::Sock {
    self.guard.sock()
  }

  /// Rejoins two shares of one stream, handing both back on a mismatch.
  ///
  /// The shares must come from one [`SockDropGuard::split_pair`] call; a
  /// mismatch returns the two halves untouched, so the caller can rebuild them
  /// and report the failure.
  pub fn reunite(rd: Self, wr: Self) -> Result<Reunited<D>, (Self, Self)> {
    let Self { guard: rd } = rd;
    let Self { guard: wr } = wr;
    match SockDropGuard::reunite_pair(rd, wr) {
      Ok(reunited) => Ok(reunited),
      Err((rd, wr)) => Err((Self::new(rd), Self::new(wr))),
    }
  }
}

/// Forwards the driver bridge to the guarded handle.
impl<D: NetDriver> AsDriverSock<D> for OwnedHalf<D> {
  #[inline]
  fn driver(&self) -> &Rc<D> {
    self.guard.driver()
  }

  #[inline]
  fn driver_sock(&self) -> &D::Sock {
    self.guard.driver_sock()
  }
}

/// Forwards the offload view to the guarded handle.
impl<D: NetDriver> AsKtlsFd for OwnedHalf<D>
where
  D::Sock: AsKtlsFd,
{
  #[inline]
  fn ktls_supported(&self) -> bool {
    self.guard.ktls_supported()
  }

  #[inline]
  fn ktls_raw_fd(&self) -> Option<i32> {
    self.guard.ktls_raw_fd()
  }

  #[inline]
  fn install_ktls(&self, tx: &KtlsKey, rx: &KtlsKey) -> IoResult<()> {
    self.guard.install_ktls(tx, rx)
  }

  #[inline]
  fn ktls_consume_close_notify(&self) -> bool {
    self.guard.ktls_consume_close_notify()
  }
}

/// Payload taken back from a guard once both halves are joined.
pub struct Reunited<D: NetDriver> {
  /// Driver and pools of the owning core.
  pub core: NetCore<D>,
  /// Registered handle.
  pub sock: D::Sock,
}

/// Error returned when two halves of different streams are reunited.
pub struct ReuniteError<R, W> {
  /// Read half handed back to the caller.
  pub rd: R,
  /// Write half handed back to the caller.
  pub wr: W,
}

impl<R, W> Debug for ReuniteError<R, W> {
  fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
    f.debug_struct("ReuniteError").finish_non_exhaustive()
  }
}

impl<R, W> Display for ReuniteError<R, W> {
  fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
    f.write_str(TXT_REUNITE)
  }
}

impl<R, W> Error for ReuniteError<R, W> {}
