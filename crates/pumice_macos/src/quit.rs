//! Lets the running operation end before the app quits.
//!
//! The Dock, a logout, and a shutdown quit the app without its window. macOS asks
//! the delegate of the app first. The delegate belongs to GPUI, which has no
//! function for this question, so this module adds the method to its class.

use std::{
    ffi::CStr,
    fmt, mem, ptr,
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

use objc2::{
    ffi::class_addMethod,
    runtime::{AnyClass, AnyObject, Imp, Sel},
    sel,
};
use objc2_app_kit::NSApplicationTerminateReply;

/// The class of GPUI that receives the questions of macOS.
const DELEGATE: &CStr = c"GPUIApplicationDelegate";

/// The result, the object, the selector, and the sender in the notation of
/// Objective-C.
const METHOD_TYPES: &CStr = c"Q@:@";

type ShouldTerminate =
    extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject) -> NSApplicationTerminateReply;

/// The way to answer the question whether the app can quit.
struct Question {
    is_busy: Box<dyn Fn() -> bool + Send + Sync>,
    on_request: Box<dyn Fn() + Send + Sync>,
    /// The app refuses only once. A user who asks again does not want to wait.
    is_refused: AtomicBool,
}

static QUESTION: OnceLock<Question> = OnceLock::new();

impl Question {
    /// The reply `TerminateLater` would let macOS wait in a loop of its own. The
    /// window could not show the reason in this time.
    fn answer(&self) -> NSApplicationTerminateReply {
        if !(self.is_busy)() || self.is_refused.swap(true, Ordering::Relaxed) {
            return NSApplicationTerminateReply::TerminateNow;
        }
        (self.on_request)();
        NSApplicationTerminateReply::TerminateCancel
    }
}

impl fmt::Debug for Question {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Question")
            .field("is_refused", &self.is_refused)
            .finish_non_exhaustive()
    }
}

/// Keeps the app open while `is_busy` returns true.
///
/// macOS asks after each Quit command, and before a logout and a shutdown. The first
/// question during an operation calls `on_request`, and the app stays open. The
/// caller then quits after the operation. The next question always quits the app.
///
/// Call the function once, before the app starts. It returns whether macOS will ask.
pub fn wait_before_quit(
    is_busy: impl Fn() -> bool + Send + Sync + 'static,
    on_request: impl Fn() + Send + Sync + 'static,
) -> bool {
    let question = Question {
        is_busy: Box::new(is_busy),
        on_request: Box::new(on_request),
        is_refused: AtomicBool::new(false),
    };
    QUESTION.set(question).is_ok() && add_method(DELEGATE)
}

/// Returns false if the class does not exist, or if it already has the method.
fn add_method(class: &CStr) -> bool {
    let Some(class) = AnyClass::get(class) else {
        return false;
    };
    // SAFETY: All function pointers have the same size. The runtime calls the
    // function only with the types in `METHOD_TYPES`.
    let method = unsafe { mem::transmute::<ShouldTerminate, Imp>(should_terminate) };
    // SAFETY: The runtime owns the class, and the class stays until the process ends.
    // The runtime locks the class during the change. The text of the types ends with
    // a zero, and the types match the ones of `ShouldTerminate`.
    unsafe {
        class_addMethod(
            ptr::from_ref(class).cast_mut(),
            sel!(applicationShouldTerminate:),
            method,
            METHOD_TYPES.as_ptr(),
        )
    }
    .as_bool()
}

extern "C-unwind" fn should_terminate(
    _: &AnyObject,
    _: Sel,
    _: *mut AnyObject,
) -> NSApplicationTerminateReply {
    QUESTION
        .get()
        .map_or(NSApplicationTerminateReply::TerminateNow, Question::answer)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, atomic::AtomicUsize};

    use objc2::{ClassType as _, msg_send, rc::Retained, runtime::ClassBuilder};
    use objc2_foundation::NSObject;

    use super::*;

    const NOW: NSApplicationTerminateReply = NSApplicationTerminateReply::TerminateNow;
    const STAY: NSApplicationTerminateReply = NSApplicationTerminateReply::TerminateCancel;

    #[test]
    fn a_running_operation_delays_the_end_of_the_app_once() {
        const CLASS: &CStr = c"PumiceTestDelegate";
        let class = ClassBuilder::new(CLASS, NSObject::class())
            .unwrap()
            .register();
        assert!(add_method(CLASS));
        assert!(!add_method(CLASS));
        assert!(!add_method(c"PumiceMissingDelegate"));

        // SAFETY: The class has the initializer of `NSObject`.
        let delegate: Retained<AnyObject> = unsafe { msg_send![class, new] };
        let ask = || -> NSApplicationTerminateReply {
            let sender: *mut AnyObject = ptr::null_mut();
            // SAFETY: `add_method` added the method with these types.
            unsafe { msg_send![&*delegate, applicationShouldTerminate: sender] }
        };
        assert_eq!(ask(), NOW);

        let is_busy = Arc::new(AtomicBool::new(false));
        let requests = Arc::new(AtomicUsize::new(0));
        let (busy, count) = (Arc::clone(&is_busy), Arc::clone(&requests));
        // This process contains no GPUI, so its class is missing.
        assert!(!wait_before_quit(
            move || busy.load(Ordering::Relaxed),
            move || {
                count.fetch_add(1, Ordering::Relaxed);
            },
        ));
        assert_eq!(ask(), NOW);
        is_busy.store(true, Ordering::Relaxed);
        assert_eq!(ask(), STAY);
        assert_eq!(requests.load(Ordering::Relaxed), 1);
        assert_eq!(ask(), NOW);
        assert_eq!(requests.load(Ordering::Relaxed), 1);
    }
}
