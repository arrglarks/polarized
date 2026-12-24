//! Desktop notifications on macOS, through the User Notifications
//! framework. It only works for an app bundle that is signed, for which the
//! ad-hoc signature of Polarized's builds should be enough.

use std::sync::Once;

use block2::{DynBlock, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{Bool, ProtocolObject};
use objc2::{AnyThread, define_class, msg_send};
use objc2_foundation::{NSBundle, NSError, NSObject, NSObjectProtocol, NSString, NSUUID};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotification,
    UNNotificationPresentationOptions, UNNotificationRequest, UNUserNotificationCenter,
    UNUserNotificationCenterDelegate,
};

use super::DesktopNotification;

pub(super) struct Desktop;

impl Desktop {
    pub(super) fn new(_app: &tauri::AppHandle) -> Self {
        Self
    }

    /// Asks macOS whether Polarized may notify, and sends `notification` if
    /// so. The first time, macOS asks the user, however long they take. From
    /// then on it answers for them.
    pub(super) fn notify(&self, notification: &DesktopNotification) -> Result<(), String> {
        let center = notification_center()?;
        let notification = notification.clone();
        let answered = RcBlock::new(move |granted: Bool, error: *mut NSError| {
            if granted.as_bool() {
                send(&notification);
            } else {
                // Refused, now or before, or macOS couldn't ask.
                log("macOS doesn't let Polarized notify", error);
            }
        });
        // Only to show them, not to play a sound.
        center.requestAuthorizationWithOptions_completionHandler(
            UNAuthorizationOptions::Alert,
            &answered,
        );
        Ok(())
    }
}

/// The app's notification center, set to show notifications even while
/// Polarized is the active app: its window can be minimised.
fn notification_center() -> Result<Retained<UNUserNotificationCenter>, String> {
    // Without a bundle, asking for the center ends the process. `tauri dev`
    // has none, though it does have the bundle's identifier.
    let bundle = NSBundle::mainBundle();
    if bundle.bundleIdentifier().is_none() || !bundle.bundlePath().to_string().ends_with(".app") {
        return Err("macOS only shows those of an app bundle, such as Polarized.app".into());
    }
    let center = UNUserNotificationCenter::currentNotificationCenter();
    static SHOWS_WHILE_ACTIVE: Once = Once::new();
    SHOWS_WHILE_ACTIVE.call_once(|| {
        let delegate = ShowsWhileActive::new();
        center.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        // The center doesn't keep it alive.
        std::mem::forget(delegate);
    });
    Ok(center)
}

fn send(notification: &DesktopNotification) {
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(&notification.title));
    content.setBody(&NSString::from_str(&notification.body));
    // No sound set: it is silent.
    let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
        &NSUUID::new().UUIDString(),
        &content,
        None,
    );
    let sent = RcBlock::new(|error: *mut NSError| {
        if !error.is_null() {
            log("a notification wasn't sent", error);
        }
    });
    UNUserNotificationCenter::currentNotificationCenter()
        .addNotificationRequest_withCompletionHandler(&request, Some(&sent));
}

/// Logs `what` with macOS's reason, if `error` is one.
fn log(what: &str, error: *mut NSError) {
    // SAFETY: the framework's completion handlers get a valid error or null.
    match unsafe { error.as_ref() } {
        Some(error) => eprintln!("notifications: {what}: {}", error.localizedDescription()),
        None => eprintln!("notifications: {what}"),
    }
}

define_class!(
    // SAFETY: NSObject has no requirements for its subclasses, and this one
    // doesn't implement Drop.
    #[unsafe(super(NSObject))]
    #[name = "PolarizedShowsNotificationsWhileActive"]
    struct ShowsWhileActive;

    unsafe impl NSObjectProtocol for ShowsWhileActive {}

    unsafe impl UNUserNotificationCenterDelegate for ShowsWhileActive {
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &UNUserNotificationCenter,
            _notification: &UNNotification,
            present: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            present
                .call((UNNotificationPresentationOptions::Banner
                    | UNNotificationPresentationOptions::List,));
        }
    }
);

impl ShowsWhileActive {
    fn new() -> Retained<Self> {
        // SAFETY: NSObject's `init` takes nothing and returns the object.
        unsafe { msg_send![Self::alloc(), init] }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outside_an_app_bundle_it_fails_rather_than_ending_the_process() {
        let notification = DesktopNotification {
            title: "Never shown".into(),
            body: "A test has no bundle.".into(),
        };
        let refused = Desktop.notify(&notification).unwrap_err();
        assert!(refused.contains("bundle"), "{refused}");
    }
}
