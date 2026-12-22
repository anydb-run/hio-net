//! Zero-allocation conversion of address literals into [`SocketAddr`].

use alloc::string::String;
use core::{
  array::IntoIter as ArrayIntoIter,
  iter::FusedIterator,
  net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6},
};

use crate::error::{NetError, Result};

/// Iterator over at most one socket address, held entirely on the stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SingleAddrIter(Option<SocketAddr>);

impl Iterator for SingleAddrIter {
  type Item = SocketAddr;

  #[inline]
  fn next(&mut self) -> Option<Self::Item> {
    self.0.take()
  }

  #[inline]
  fn size_hint(&self) -> (usize, Option<usize>) {
    let len = usize::from(self.0.is_some());
    (len, Some(len))
  }

  #[inline]
  fn count(self) -> usize {
    usize::from(self.0.is_some())
  }
}

impl ExactSizeIterator for SingleAddrIter {
  #[inline]
  fn len(&self) -> usize {
    usize::from(self.0.is_some())
  }
}

impl FusedIterator for SingleAddrIter {}

/// Conversion into socket addresses without touching the heap.
///
/// Unlike the standard `ToSocketAddrs`, an implementation never performs DNS
/// resolution: text is parsed as a numeric address in place and any other
/// source yields addresses already held in memory. Name resolution belongs to
/// the higher `hio_dns` layer.
pub trait ToSockAddr {
  /// Iterator produced by [`ToSockAddr::to_sock_addr`].
  type Iter: Iterator<Item = SocketAddr>;

  /// Convert `self` into its socket address iterator.
  fn to_sock_addr(&self) -> Result<Self::Iter>;

  /// Return the first socket address, failing when the source is empty.
  #[inline]
  fn first_sock_addr(&self) -> Result<SocketAddr> {
    self.to_sock_addr()?.next().ok_or(NetError::EmptyAddr)
  }
}

impl ToSockAddr for SocketAddr {
  type Iter = SingleAddrIter;

  #[inline]
  fn to_sock_addr(&self) -> Result<Self::Iter> {
    Ok(SingleAddrIter(Some(*self)))
  }
}

impl ToSockAddr for SocketAddrV4 {
  type Iter = SingleAddrIter;

  #[inline]
  fn to_sock_addr(&self) -> Result<Self::Iter> {
    Ok(SingleAddrIter(Some(SocketAddr::V4(*self))))
  }
}

impl ToSockAddr for SocketAddrV6 {
  type Iter = SingleAddrIter;

  #[inline]
  fn to_sock_addr(&self) -> Result<Self::Iter> {
    Ok(SingleAddrIter(Some(SocketAddr::V6(*self))))
  }
}

impl ToSockAddr for (IpAddr, u16) {
  type Iter = SingleAddrIter;

  #[inline]
  fn to_sock_addr(&self) -> Result<Self::Iter> {
    Ok(SingleAddrIter(Some(SocketAddr::new(self.0, self.1))))
  }
}

impl ToSockAddr for (Ipv4Addr, u16) {
  type Iter = SingleAddrIter;

  #[inline]
  fn to_sock_addr(&self) -> Result<Self::Iter> {
    Ok(SingleAddrIter(Some(SocketAddr::new(
      IpAddr::V4(self.0),
      self.1,
    ))))
  }
}

impl ToSockAddr for (Ipv6Addr, u16) {
  type Iter = SingleAddrIter;

  #[inline]
  fn to_sock_addr(&self) -> Result<Self::Iter> {
    Ok(SingleAddrIter(Some(SocketAddr::new(
      IpAddr::V6(self.0),
      self.1,
    ))))
  }
}

impl ToSockAddr for ([u8; 4], u16) {
  type Iter = SingleAddrIter;

  #[inline]
  fn to_sock_addr(&self) -> Result<Self::Iter> {
    Ok(SingleAddrIter(Some(SocketAddr::new(
      IpAddr::V4(Ipv4Addr::from(self.0)),
      self.1,
    ))))
  }
}

impl ToSockAddr for ([u8; 16], u16) {
  type Iter = SingleAddrIter;

  #[inline]
  fn to_sock_addr(&self) -> Result<Self::Iter> {
    Ok(SingleAddrIter(Some(SocketAddr::new(
      IpAddr::V6(Ipv6Addr::from(self.0)),
      self.1,
    ))))
  }
}

impl ToSockAddr for str {
  type Iter = SingleAddrIter;

  #[inline]
  fn to_sock_addr(&self) -> Result<Self::Iter> {
    Ok(SingleAddrIter(Some(self.parse::<SocketAddr>()?)))
  }
}

impl ToSockAddr for String {
  type Iter = SingleAddrIter;

  #[inline]
  fn to_sock_addr(&self) -> Result<Self::Iter> {
    self.as_str().to_sock_addr()
  }
}

impl ToSockAddr for (&str, u16) {
  type Iter = SingleAddrIter;

  #[inline]
  fn to_sock_addr(&self) -> Result<Self::Iter> {
    Ok(SingleAddrIter(Some(SocketAddr::new(
      self.0.parse::<IpAddr>()?,
      self.1,
    ))))
  }
}

impl ToSockAddr for (String, u16) {
  type Iter = SingleAddrIter;

  #[inline]
  fn to_sock_addr(&self) -> Result<Self::Iter> {
    (self.0.as_str(), self.1).to_sock_addr()
  }
}

impl<const N: usize> ToSockAddr for [SocketAddr; N] {
  type Iter = ArrayIntoIter<SocketAddr, N>;

  #[inline]
  fn to_sock_addr(&self) -> Result<Self::Iter> {
    Ok((*self).into_iter())
  }
}

impl<T: ToSockAddr + ?Sized> ToSockAddr for &T {
  type Iter = T::Iter;

  #[inline]
  fn to_sock_addr(&self) -> Result<Self::Iter> {
    (*self).to_sock_addr()
  }
}
