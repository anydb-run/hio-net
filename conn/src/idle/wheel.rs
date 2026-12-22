//! Four-level hashed timing wheel over parked-connection deadlines.

use core::mem::take;

use hio_trait::IdleKey;

/// Milliseconds covered by one slot of level 0.
const TICK_MS: u64 = 1;
/// Levels of the hierarchy.
const LEVEL_CNT: usize = 4;
/// Slots per level, a power of two so slot selection is a mask.
const SLOT_PER_LEVEL: usize = 256;
/// Total intrusive list heads across every level.
const SLOT_CNT: usize = LEVEL_CNT * SLOT_PER_LEVEL;
/// Words of the per-level occupancy bitmap.
const WORD_PER_LEVEL: usize = SLOT_PER_LEVEL / 64;
/// Sentinel of an absent list head or node index.
pub(super) const NO_NODE: u32 = u32::MAX;

/// Milliseconds one rotation of `level` spans.
#[inline]
const fn level_tick_ms(level: usize) -> u64 {
  TICK_MS << (level * 8)
}

/// One armed deadline linked into a slot.
struct WheelNode {
  /// Connection the deadline belongs to.
  key: IdleKey,
  /// Absolute pool-relative deadline in milliseconds.
  deadline_ms: u64,
  /// Previous node in the slot list, or [`NO_NODE`].
  prev: u32,
  /// Next node in the slot list, or the free-list link when unlinked.
  next: u32,
  /// Slot currently holding the node.
  slot: u16,
}

/// Four-level hashed timing wheel keyed by parked connection.
pub(super) struct TimerWheel {
  /// Intrusive list heads, indexed by `level * SLOT_PER_LEVEL + slot`.
  head_li: Vec<u32>,
  /// Occupancy bits, indexed by level then word inside the level.
  bit_li: [u64; LEVEL_CNT * WORD_PER_LEVEL],
  /// Node storage; freed entries are reused through `free`.
  node_li: Vec<WheelNode>,
  /// Reusable chain buffer of one cascade, so a boundary allocates nothing.
  scratch_li: Vec<u32>,
  /// Head of the freed-node list, or [`NO_NODE`].
  free: u32,
  /// Next millisecond boundary to process.
  cursor_ms: u64,
  /// Number of linked nodes.
  armed: usize,
}

impl TimerWheel {
  /// Creates an empty wheel whose first boundary is millisecond zero.
  pub(super) fn new() -> Self {
    Self {
      head_li: vec![NO_NODE; SLOT_CNT],
      bit_li: [0; LEVEL_CNT * WORD_PER_LEVEL],
      node_li: Vec::new(),
      scratch_li: Vec::new(),
      free: NO_NODE,
      cursor_ms: 0,
      armed: 0,
    }
  }

  /// Armed nodes and the current node storage capacity.
  #[inline]
  pub(super) fn node_stat(&self) -> (usize, usize) {
    (self.armed, self.node_li.capacity())
  }

  /// Earlier boundary the wheel will process, or `None` when nothing is armed.
  pub(super) fn next_boundary_ms(&self) -> Option<u64> {
    if self.armed == 0 {
      return None;
    }
    let mut best: Option<u64> = None;
    for level in 0..LEVEL_CNT {
      let tick = level_tick_ms(level);
      let start = self.cursor_ms.div_ceil(tick);
      let Some(slot_idx) = self.next_set(level, start & (SLOT_PER_LEVEL as u64 - 1)) else {
        continue;
      };
      let base = start - (start & (SLOT_PER_LEVEL as u64 - 1));
      let boundary = (base + slot_idx) * tick;
      best = Some(best.map_or(boundary, |best| best.min(boundary)));
    }
    best
  }

  /// Whether any armed deadline falls at or before `now_ms`.
  #[inline]
  pub(super) fn has_due(&self, now_ms: u64) -> bool {
    self.next_boundary_ms().is_some_and(|next| next <= now_ms)
  }

  /// Arms `key` at `deadline_ms` and returns its node index.
  pub(super) fn insert(&mut self, key: IdleKey, deadline_ms: u64, ref_ms: u64) -> u32 {
    let node_idx = self.alloc();
    self.node_li[node_idx as usize] = WheelNode {
      key,
      deadline_ms,
      prev: NO_NODE,
      next: NO_NODE,
      slot: 0,
    };
    self.place(node_idx, deadline_ms, ref_ms.max(self.cursor_ms));
    self.armed += 1;
    node_idx
  }

  /// Removes one armed node in O(1).
  pub(super) fn remove(&mut self, node_idx: u32) {
    if node_idx == NO_NODE {
      return;
    }
    self.detach(node_idx);
    self.release(node_idx);
    self.armed -= 1;
  }

  /// Cascades and fires every boundary up to `now_ms`, appending due keys.
  pub(super) fn drain(&mut self, now_ms: u64, out: &mut Vec<IdleKey>) {
    while let Some(boundary) = self.next_boundary_ms() {
      if boundary > now_ms {
        break;
      }
      self.cascade(boundary);
      self.fire(boundary, out);
      self.cursor_ms = boundary + 1;
    }
    if self.armed == 0 && !self.node_li.is_empty() {
      self.node_li = Vec::new();
      self.scratch_li = Vec::new();
      self.free = NO_NODE;
      self.cursor_ms = now_ms;
    }
  }

  #[inline]
  fn set_bit(&mut self, slot: usize) {
    self.bit_li[slot / 64] |= 1u64 << (slot % 64);
  }

  #[inline]
  fn clear_bit(&mut self, slot: usize) {
    self.bit_li[slot / 64] &= !(1u64 << (slot % 64));
  }

  /// Absolute slot index at or after `start` that holds a node, using O(1) word CTZ.
  fn next_set(&self, level: usize, start: u64) -> Option<u64> {
    let start = start as usize;
    let word_base = level * WORD_PER_LEVEL;
    let start_word = start / 64;
    let start_bit = start % 64;
    let first = self.bit_li[word_base + start_word] & (!0u64 << start_bit);
    if first != 0 {
      return Some((start_word * 64 + first.trailing_zeros() as usize) as u64);
    }
    for word_idx in (start_word + 1)..WORD_PER_LEVEL {
      let word = self.bit_li[word_base + word_idx];
      if word != 0 {
        return Some((word_idx * 64 + word.trailing_zeros() as usize) as u64);
      }
    }
    for word_idx in 0..=start_word {
      let mask = if word_idx == start_word {
        (1u64 << start_bit).wrapping_sub(1)
      } else {
        !0u64
      };
      let word = self.bit_li[word_base + word_idx] & mask;
      if word != 0 {
        return Some((SLOT_PER_LEVEL + word_idx * 64 + word.trailing_zeros() as usize) as u64);
      }
    }
    None
  }

  /// Allocates one node index, growing the storage or reusing a freed entry.
  fn alloc(&mut self) -> u32 {
    if self.free != NO_NODE {
      let node_idx = self.free;
      self.free = self.node_li[node_idx as usize].next;
      return node_idx;
    }
    let node_idx = self.node_li.len() as u32;
    self.node_li.push(WheelNode {
      key: IdleKey::from_u64(0),
      deadline_ms: 0,
      prev: NO_NODE,
      next: NO_NODE,
      slot: 0,
    });
    node_idx
  }

  /// Returns one detached node to the free list.
  fn release(&mut self, node_idx: u32) {
    self.node_li[node_idx as usize].next = self.free;
    self.free = node_idx;
  }

  /// Picks a level for `deadline_ms` and links the node into its slot.
  fn place(&mut self, node_idx: u32, deadline_ms: u64, ref_ms: u64) {
    let target = deadline_ms.max(ref_ms);
    let delay = target - ref_ms;
    let mut level = 0;
    while level + 1 < LEVEL_CNT && delay >= level_tick_ms(level) * SLOT_PER_LEVEL as u64 {
      level += 1;
    }
    let tick = level_tick_ms(level);
    let mut tick_idx = target.div_ceil(tick);
    let min_idx = ref_ms.div_ceil(tick);
    if tick_idx < min_idx {
      tick_idx = min_idx;
    }
    let slot = level * SLOT_PER_LEVEL + (tick_idx % SLOT_PER_LEVEL as u64) as usize;
    let head = self.head_li[slot];
    self.node_li[node_idx as usize].prev = NO_NODE;
    self.node_li[node_idx as usize].next = head;
    self.node_li[node_idx as usize].slot = slot as u16;
    if head != NO_NODE {
      self.node_li[head as usize].prev = node_idx;
    }
    self.head_li[slot] = node_idx;
    self.set_bit(slot);
  }

  /// Unlinks one node without releasing its storage.
  fn detach(&mut self, node_idx: u32) {
    let (prev, next, slot) = {
      let node = &self.node_li[node_idx as usize];
      (node.prev, node.next, usize::from(node.slot))
    };
    if prev != NO_NODE {
      self.node_li[prev as usize].next = next;
    } else {
      self.head_li[slot] = next;
      if next == NO_NODE {
        self.clear_bit(slot);
      }
    }
    if next != NO_NODE {
      self.node_li[next as usize].prev = prev;
    }
  }

  /// Redistributes the nodes of one slot into lower levels at `boundary`.
  fn cascade(&mut self, boundary: u64) {
    let mut batch = take(&mut self.scratch_li);
    for level in (1..LEVEL_CNT).rev() {
      let tick = level_tick_ms(level);
      if !boundary.is_multiple_of(tick) {
        continue;
      }
      let slot = level * SLOT_PER_LEVEL + ((boundary / tick) % SLOT_PER_LEVEL as u64) as usize;
      let mut node_idx = self.head_li[slot];
      if node_idx == NO_NODE {
        continue;
      }
      self.head_li[slot] = NO_NODE;
      self.clear_bit(slot);
      batch.clear();
      while node_idx != NO_NODE {
        batch.push(node_idx);
        node_idx = self.node_li[node_idx as usize].next;
      }
      for &node_idx in &batch {
        self.node_li[node_idx as usize].prev = NO_NODE;
        self.node_li[node_idx as usize].next = NO_NODE;
        let deadline = self.node_li[node_idx as usize].deadline_ms;
        self.place(node_idx, deadline, boundary);
      }
    }
    self.scratch_li = batch;
  }

  /// Emits every node of the level-0 slot for `boundary`.
  fn fire(&mut self, boundary: u64, out: &mut Vec<IdleKey>) {
    let slot = (boundary % SLOT_PER_LEVEL as u64) as usize;
    let mut node_idx = self.head_li[slot];
    if node_idx == NO_NODE {
      return;
    }
    self.head_li[slot] = NO_NODE;
    self.clear_bit(slot);
    while node_idx != NO_NODE {
      let node = &mut self.node_li[node_idx as usize];
      let next = node.next;
      out.push(node.key);
      node.next = self.free;
      node.prev = NO_NODE;
      self.free = node_idx;
      self.armed -= 1;
      node_idx = next;
    }
  }
}
