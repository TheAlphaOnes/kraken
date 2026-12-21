/// Lets a held letter key repeat. macOS shows its accent menu instead unless
/// an app opts out, which breaks typing in a terminal and an editor.
pub fn enable() {
    #[cfg(target_os = "macos")]
    {
        use objc2_foundation::{NSDictionary, NSNumber, NSString, NSUserDefaults, ns_string};

        let defaults = NSDictionary::<NSString, objc2::runtime::AnyObject>::from_slices(
            &[ns_string!("ApplePressAndHoldEnabled")],
            &[NSNumber::new_bool(false).as_ref()],
        );
        // SAFETY: The dictionary holds a property list value. Registered values
        // are fallbacks, so a choice the user made still wins.
        unsafe { NSUserDefaults::standardUserDefaults().registerDefaults(&defaults) };
    }
}
