//! Weighted fair queueing group constants shared by server tasks.

use core::num::NonZeroU32;

use hio_exec::{DEFAULT_SHARE, SchedGroup, try_group_share, try_set_group_share};

/// Raw identifier of the background maintenance scheduling group.
const BACKGROUND_GROUP_ID: u8 = 1;

/// Foreground group carrying accepted and resumed client session tasks.
pub(super) const OLTP_GROUP: SchedGroup = SchedGroup::DEFAULT;

/// Background group carrying cancel-pump and maintenance tasks.
pub(super) const BACKGROUND_GROUP: SchedGroup = match SchedGroup::from_raw(BACKGROUND_GROUP_ID) {
  Some(group) => group,
  None => SchedGroup::DEFAULT,
};

/// Fair share installed for [`BACKGROUND_GROUP`] on a fresh core (1:4 vs `DEFAULT_SHARE`).
const BACKGROUND_SHARE: NonZeroU32 = match NonZeroU32::new(250) {
  Some(share) => share,
  None => NonZeroU32::MIN,
};

/// Installs the default background share when the current core still holds
/// [`DEFAULT_SHARE`], leaving an already tuned core untouched.
pub(super) fn install_default_share() -> bool {
  let Ok(background_share) = try_group_share(BACKGROUND_GROUP) else {
    return false;
  };
  if background_share == DEFAULT_SHARE {
    let _ = try_set_group_share(BACKGROUND_GROUP, BACKGROUND_SHARE);
  }
  true
}
