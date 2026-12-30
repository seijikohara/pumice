//! The sound of the Finder for a move to the Trash.

use objc2::AnyThread as _;
use objc2_app_kit::NSSound;
use objc2_foundation::NSString;

const TRASH_SOUND: &str = "/System/Library/Components/CoreAudio.component/Contents/SharedSupport/SystemSounds/dock/drag to trash.aif";

/// Plays the sound that the Finder uses. No sound plays if macOS lacks the file.
///
/// Call the function on the main thread. The sound continues in the background.
pub fn play_trash_sound() {
    let sound = NSSound::initWithContentsOfFile_byReference(
        NSSound::alloc(),
        &NSString::from_str(TRASH_SOUND),
        true,
    );
    match sound {
        Some(sound) => {
            sound.play();
        }
        None => log::warn!("macOS has no sound at {TRASH_SOUND}"),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn this_macos_has_the_sound() {
        assert!(Path::new(TRASH_SOUND).is_file());
    }
}
