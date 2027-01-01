//! Game controller support with PS5 DualSense, Xbox, and Generic profiles.
//! On macOS, uses Apple GameController.framework (`GCController`) for PS5/Xbox/MFi/Switch
//! controllers and falls back to IOKit (`IOHIDManager`) for raw USB/Bluetooth HID gamepads.

use crate::game::GameInputs;

pub const STICK_DEADZONE: f32 = 0.35;

/// User-selectable controller profile mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControllerProfile {
    Auto,
    Ps5,
    Xbox,
    Generic,
}

impl ControllerProfile {
    pub fn next(self) -> Self {
        match self {
            Self::Auto => Self::Ps5,
            Self::Ps5 => Self::Xbox,
            Self::Xbox => Self::Generic,
            Self::Generic => Self::Auto,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Ps5 => "PS5 DualSense",
            Self::Xbox => "Xbox",
            Self::Generic => "Generic",
        }
    }
}

/// Concrete hardware profile resolved for a controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetectedKind {
    Ps5,
    Xbox,
    Generic,
}

impl DetectedKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ps5 => "PS5 DualSense",
            Self::Xbox => "Xbox",
            Self::Generic => "Generic",
        }
    }

    pub fn controls_summary(self) -> &'static str {
        match self {
            Self::Ps5 => "[D-Pad/Stick] 8-Way  [Sq/Tri/R1] LP/MP/HP  [X/O/R2] LK/MK/HK  [Create] Coin  [Options] 1P  [Pad] 2P  [L1] Panel",
            Self::Xbox => "[D-Pad/Stick] 8-Way  [X/Y/RB] LP/MP/HP  [A/B/RT] LK/MK/HK  [View] Coin  [Menu] 1P  [Share] 2P  [LB] Panel",
            Self::Generic => "[D-Pad/Stick] 8-Way  [W/N/R1] LP/MP/HP  [S/E/R2] LK/MK/HK  [Select] Coin  [Start] 1P  [L1] Panel",
        }
    }
}

/// Infers whether a connected gamepad is PS5/PlayStation, Xbox, or Generic.
pub fn detect_controller_kind(
    name: &str,
    category: &str,
    vendor_id: Option<u32>,
) -> DetectedKind {
    let combined = format!("{name} {category}").to_ascii_lowercase();
    if combined.contains("dualsense")
        || combined.contains("dualshock")
        || combined.contains("playstation")
        || combined.contains("ps5")
        || combined.contains("ps4")
        || vendor_id == Some(0x054C)
    {
        DetectedKind::Ps5
    } else if combined.contains("xbox")
        || combined.contains("xinput")
        || combined.contains("microsoft")
        || vendor_id == Some(0x045E)
    {
        DetectedKind::Xbox
    } else {
        DetectedKind::Generic
    }
}

/// Normalized snapshot of one physical game controller's state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GamepadSnapshot {
    pub stick_x: f32,
    pub stick_y: f32,
    pub dpad_left: bool,
    pub dpad_right: bool,
    pub dpad_up: bool,
    pub dpad_down: bool,
    pub south: bool,
    pub east: bool,
    pub west: bool,
    pub north: bool,
    pub l1: bool,
    pub r1: bool,
    pub l2: bool,
    pub r2: bool,
    pub l3: bool,
    pub r3: bool,
    pub start: bool,
    pub select: bool,
    pub home: bool,
    pub touchpad: bool,
    pub share: bool,
}

/// Connected controller descriptor plus live input snapshot.
#[derive(Clone, Debug)]
pub struct ControllerInfo {
    pub name: String,
    pub category: String,
    pub backend: &'static str,
    pub vendor_id: Option<u32>,
    pub detected_kind: DetectedKind,
    pub state: GamepadSnapshot,
}

impl ControllerInfo {
    pub fn effective_kind(&self, selected: ControllerProfile) -> DetectedKind {
        match selected {
            ControllerProfile::Auto => self.detected_kind,
            ControllerProfile::Ps5 => DetectedKind::Ps5,
            ControllerProfile::Xbox => DetectedKind::Xbox,
            ControllerProfile::Generic => DetectedKind::Generic,
        }
    }
}

/// Mapped Street Fighter 6-button arcade + UI actions produced by a controller snapshot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ControllerMappedInput {
    pub left: bool,
    pub right: bool,
    pub up: bool,
    pub down: bool,
    pub lp: bool,
    pub mp: bool,
    pub hp: bool,
    pub lk: bool,
    pub mk: bool,
    pub hk: bool,
    pub coin: bool,
    pub start1: bool,
    pub start2: bool,
    pub toggle_panel: bool,
    pub toggle_scanlines: bool,
    pub cycle_profile: bool,
}

/// Maps a normalized `GamepadSnapshot` under a resolved `DetectedKind` profile
/// using the standard Capcom 6-button pad layout (`LP/MP/HP` + `LK/MK/HK`).
pub fn map_snapshot_with_kind(
    s: &GamepadSnapshot,
    kind: DetectedKind,
) -> ControllerMappedInput {
    let left = s.dpad_left || s.stick_x < -STICK_DEADZONE;
    let right = s.dpad_right || s.stick_x > STICK_DEADZONE;
    let up = s.dpad_up || s.stick_y > STICK_DEADZONE;
    let down = s.dpad_down || s.stick_y < -STICK_DEADZONE;

    match kind {
        DetectedKind::Ps5 => ControllerMappedInput {
            left,
            right,
            up,
            down,
            lp: s.west,
            mp: s.north,
            hp: s.r1,
            lk: s.south,
            mk: s.east,
            hk: s.r2,
            coin: s.select,
            start1: s.start,
            start2: s.touchpad,
            toggle_panel: s.l1 || s.home,
            toggle_scanlines: s.l2 && s.l3,
            cycle_profile: s.r3,
        },
        DetectedKind::Xbox => ControllerMappedInput {
            left,
            right,
            up,
            down,
            lp: s.west,
            mp: s.north,
            hp: s.r1,
            lk: s.south,
            mk: s.east,
            hk: s.r2,
            coin: s.select,
            start1: s.start,
            start2: s.share,
            toggle_panel: s.l1 || s.home,
            toggle_scanlines: s.l2 && s.l3,
            cycle_profile: s.r3,
        },
        DetectedKind::Generic => ControllerMappedInput {
            left,
            right,
            up,
            down,
            lp: s.west,
            mp: s.north,
            hp: s.r1,
            lk: s.south,
            mk: s.east,
            hk: s.r2,
            coin: s.select,
            start1: s.start,
            start2: s.touchpad || s.share,
            toggle_panel: s.l1 || s.home,
            toggle_scanlines: s.l2 && s.l3,
            cycle_profile: s.r3,
        },
    }
}

/// Edge-triggered UI commands extracted from controller state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ControllerUiEvents {
    pub toggle_panel: bool,
    pub toggle_scanlines: bool,
    pub cycle_profile: bool,
}

/// Aggregates connected controllers, resolves profiles, and merges into `GameInputs`.
pub struct ControllerManager {
    pub selected_profile: ControllerProfile,
    pub controllers: Vec<ControllerInfo>,
    prev_panel: bool,
    prev_scanlines: bool,
    prev_cycle_profile: bool,
    #[cfg(target_os = "macos")]
    backend: macos::MacControllerBackend,
    #[cfg(target_os = "windows")]
    backend: windows::WindowsControllerBackend,
    #[cfg(target_os = "linux")]
    backend: linux::LinuxControllerBackend,
}

impl ControllerManager {
    pub fn new() -> Self {
        Self {
            selected_profile: ControllerProfile::Auto,
            controllers: Vec::new(),
            prev_panel: false,
            prev_scanlines: false,
            prev_cycle_profile: false,
            #[cfg(target_os = "macos")]
            backend: macos::MacControllerBackend::new(),
            #[cfg(target_os = "windows")]
            backend: windows::WindowsControllerBackend::new(),
            #[cfg(target_os = "linux")]
            backend: linux::LinuxControllerBackend::new(),
        }
    }

    /// Polls OS controllers and returns merged `(GameInputs, ControllerUiEvents)`.
    pub fn poll(&mut self) -> (GameInputs, ControllerUiEvents) {
        #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
        {
            self.controllers = self.backend.poll();
        }
        self.evaluate_controllers()
    }

    pub fn evaluate_controllers(&mut self) -> (GameInputs, ControllerUiEvents) {
        let mut inputs = GameInputs::default();
        let mut raw_panel = false;
        let mut raw_scanlines = false;
        let mut raw_cycle = false;

        if let Some(p1) = self.controllers.first() {
            let kind = p1.effective_kind(self.selected_profile);
            let m = map_snapshot_with_kind(&p1.state, kind);
            inputs.p1.left |= m.left;
            inputs.p1.right |= m.right;
            inputs.p1.up |= m.up;
            inputs.p1.down |= m.down;
            inputs.p1.lp |= m.lp;
            inputs.p1.mp |= m.mp;
            inputs.p1.hp |= m.hp;
            inputs.p1.lk |= m.lk;
            inputs.p1.mk |= m.mk;
            inputs.p1.hk |= m.hk;
            inputs.coin1 |= m.coin;
            inputs.start1 |= m.start1;
            inputs.start2 |= m.start2;
            raw_panel |= m.toggle_panel;
            raw_scanlines |= m.toggle_scanlines;
            raw_cycle |= m.cycle_profile;
        }

        if let Some(p2) = self.controllers.get(1) {
            let kind = p2.effective_kind(self.selected_profile);
            let m = map_snapshot_with_kind(&p2.state, kind);
            inputs.p2.left |= m.left;
            inputs.p2.right |= m.right;
            inputs.p2.up |= m.up;
            inputs.p2.down |= m.down;
            inputs.p2.lp |= m.lp;
            inputs.p2.mp |= m.mp;
            inputs.p2.hp |= m.hp;
            inputs.p2.lk |= m.lk;
            inputs.p2.mk |= m.mk;
            inputs.p2.hk |= m.hk;
            inputs.coin2 |= m.coin;
            inputs.start2 |= m.start1 || m.start2;
        }

        let ui = ControllerUiEvents {
            toggle_panel: raw_panel && !self.prev_panel,
            toggle_scanlines: raw_scanlines && !self.prev_scanlines,
            cycle_profile: raw_cycle && !self.prev_cycle_profile,
        };
        self.prev_panel = raw_panel;
        self.prev_scanlines = raw_scanlines;
        self.prev_cycle_profile = raw_cycle;

        (inputs, ui)
    }

    pub fn active_profile_label(&self) -> &'static str {
        if let Some(c) = self.controllers.first() {
            c.effective_kind(self.selected_profile).label()
        } else {
            self.selected_profile.label()
        }
    }

    pub fn active_controls_summary(&self) -> &'static str {
        if let Some(c) = self.controllers.first() {
            c.effective_kind(self.selected_profile).controls_summary()
        } else {
            DetectedKind::Generic.controls_summary()
        }
    }
}

impl Default for ControllerManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use super::{detect_controller_kind, ControllerInfo, GamepadSnapshot};
    use objc::runtime::{Class, Object, BOOL, NO, YES};
    use objc::{msg_send, sel, sel_impl};
    use std::ffi::{c_void, CStr};
    use std::os::raw::c_char;
    use std::ptr;

    type CFTypeRef = *const c_void;
    type CFAllocatorRef = *const c_void;
    type CFStringRef = *const c_void;
    type CFDictionaryRef = *const c_void;
    type CFArrayRef = *const c_void;
    type CFSetRef = *const c_void;
    type CFNumberRef = *const c_void;
    type CFRunLoopRef = *const c_void;
    type IOHIDManagerRef = *mut c_void;
    type IOHIDDeviceRef = *mut c_void;
    type IOHIDElementRef = *mut c_void;
    type IOHIDValueRef = *mut c_void;

    const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
    const K_CF_NUMBER_SINT32_TYPE: isize = 3;
    const K_IO_HID_OPTIONS_NONE: u32 = 0;

    #[link(name = "GameController", kind = "framework")]
    extern "C" {}

    #[link(name = "Foundation", kind = "framework")]
    extern "C" {}

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFRunLoopDefaultMode: CFStringRef;
        static kCFTypeDictionaryKeyCallBacks: u8;
        static kCFTypeDictionaryValueCallBacks: u8;
        static kCFTypeArrayCallBacks: u8;

        fn CFRelease(cf: CFTypeRef);
        fn CFGetTypeID(cf: CFTypeRef) -> usize;
        fn CFStringGetTypeID() -> usize;
        fn CFNumberGetTypeID() -> usize;
        fn CFRunLoopGetCurrent() -> CFRunLoopRef;
        fn CFStringCreateWithBytes(
            alloc: CFAllocatorRef,
            bytes: *const u8,
            num_bytes: isize,
            encoding: u32,
            is_external: u8,
        ) -> CFStringRef;
        fn CFStringGetCString(
            the_string: CFStringRef,
            buffer: *mut c_char,
            buffer_size: isize,
            encoding: u32,
        ) -> u8;
        fn CFNumberCreate(
            alloc: CFAllocatorRef,
            the_type: isize,
            value_ptr: *const c_void,
        ) -> CFNumberRef;
        fn CFNumberGetValue(
            number: CFNumberRef,
            the_type: isize,
            value_ptr: *mut c_void,
        ) -> u8;
        fn CFDictionaryCreate(
            allocator: CFAllocatorRef,
            keys: *const *const c_void,
            values: *const *const c_void,
            num_values: isize,
            key_callbacks: *const c_void,
            value_callbacks: *const c_void,
        ) -> CFDictionaryRef;
        fn CFArrayCreate(
            allocator: CFAllocatorRef,
            values: *const *const c_void,
            num_values: isize,
            callbacks: *const c_void,
        ) -> CFArrayRef;
        fn CFArrayGetCount(the_array: CFArrayRef) -> isize;
        fn CFArrayGetValueAtIndex(the_array: CFArrayRef, idx: isize) -> *const c_void;
        fn CFSetGetCount(the_set: CFSetRef) -> isize;
        fn CFSetGetValues(the_set: CFSetRef, values: *mut *const c_void);
    }

    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        fn IOHIDManagerCreate(allocator: CFAllocatorRef, options: u32) -> IOHIDManagerRef;
        fn IOHIDManagerOpen(manager: IOHIDManagerRef, options: u32) -> i32;
        fn IOHIDManagerClose(manager: IOHIDManagerRef, options: u32) -> i32;
        fn IOHIDManagerSetDeviceMatchingMultiple(manager: IOHIDManagerRef, multiple: CFArrayRef);
        fn IOHIDManagerScheduleWithRunLoop(
            manager: IOHIDManagerRef,
            run_loop: CFRunLoopRef,
            run_loop_mode: CFStringRef,
        );
        fn IOHIDManagerCopyDevices(manager: IOHIDManagerRef) -> CFSetRef;
        fn IOHIDDeviceGetProperty(device: IOHIDDeviceRef, key: CFStringRef) -> CFTypeRef;
        fn IOHIDDeviceCopyMatchingElements(
            device: IOHIDDeviceRef,
            matching: CFDictionaryRef,
            options: u32,
        ) -> CFArrayRef;
        fn IOHIDDeviceGetValue(
            device: IOHIDDeviceRef,
            element: IOHIDElementRef,
            value: *mut IOHIDValueRef,
        ) -> i32;
        fn IOHIDElementGetType(element: IOHIDElementRef) -> u32;
        fn IOHIDElementGetUsagePage(element: IOHIDElementRef) -> u32;
        fn IOHIDElementGetUsage(element: IOHIDElementRef) -> u32;
        fn IOHIDElementGetLogicalMin(element: IOHIDElementRef) -> isize;
        fn IOHIDElementGetLogicalMax(element: IOHIDElementRef) -> isize;
        fn IOHIDValueGetIntegerValue(value: IOHIDValueRef) -> isize;
    }

    pub struct MacControllerBackend {
        hid_manager: IOHIDManagerRef,
        key_vendor_id: CFStringRef,
        key_product: CFStringRef,
    }

    impl MacControllerBackend {
        pub fn new() -> Self {
            unsafe {
                if let Some(gc_cls) = Class::get("GCController") {
                    let responds_bg: BOOL = msg_send![
                        gc_cls,
                        respondsToSelector: sel!(setShouldMonitorBackgroundEvents:)
                    ];
                    if responds_bg != NO {
                        let _: () = msg_send![gc_cls, setShouldMonitorBackgroundEvents: YES];
                    }
                    let responds_disc: BOOL = msg_send![
                        gc_cls,
                        respondsToSelector: sel!(startWirelessControllerDiscoveryWithCompletionHandler:)
                    ];
                    if responds_disc != NO {
                        let nil_handler: *mut Object = ptr::null_mut();
                        let _: () = msg_send![
                            gc_cls,
                            startWirelessControllerDiscoveryWithCompletionHandler: nil_handler
                        ];
                    }
                }

                Self {
                    hid_manager: create_hid_gamepad_manager(),
                    key_vendor_id: cf_str("VendorID"),
                    key_product: cf_str("Product"),
                }
            }
        }

        pub fn poll(&self) -> Vec<ControllerInfo> {
            let mut out = Vec::new();
            unsafe {
                poll_gc_controllers(&mut out);
                if !self.hid_manager.is_null() {
                    poll_raw_hid_controllers(
                        self.hid_manager,
                        self.key_vendor_id,
                        self.key_product,
                        &mut out,
                    );
                }
            }
            out
        }
    }

    impl Drop for MacControllerBackend {
        fn drop(&mut self) {
            unsafe {
                if !self.hid_manager.is_null() {
                    IOHIDManagerClose(self.hid_manager, K_IO_HID_OPTIONS_NONE);
                    CFRelease(self.hid_manager);
                }
                if !self.key_vendor_id.is_null() {
                    CFRelease(self.key_vendor_id);
                }
                if !self.key_product.is_null() {
                    CFRelease(self.key_product);
                }
            }
        }
    }

    unsafe fn cf_str(s: &str) -> CFStringRef {
        CFStringCreateWithBytes(
            ptr::null(),
            s.as_ptr(),
            s.len() as isize,
            K_CF_STRING_ENCODING_UTF8,
            0,
        )
    }

    unsafe fn nsstring_to_string(ns: *mut Object) -> String {
        if ns.is_null() {
            return String::new();
        }
        let ptr: *const c_char = msg_send![ns, UTF8String];
        if ptr.is_null() {
            String::new()
        } else {
            CStr::from_ptr(ptr).to_string_lossy().into_owned()
        }
    }

    unsafe fn btn_pressed(btn: *mut Object) -> bool {
        if btn.is_null() {
            return false;
        }
        let p: BOOL = msg_send![btn, isPressed];
        p != NO
    }

    unsafe fn btn_value(btn: *mut Object) -> f32 {
        if btn.is_null() {
            return 0.0;
        }
        let v: f32 = msg_send![btn, value];
        v
    }

    unsafe fn axis_value(axis: *mut Object) -> f32 {
        if axis.is_null() {
            return 0.0;
        }
        let v: f32 = msg_send![axis, value];
        v
    }

    unsafe fn poll_gc_controllers(out: &mut Vec<ControllerInfo>) {
        let Some(gc_cls) = Class::get("GCController") else {
            return;
        };
        let arr: *mut Object = msg_send![gc_cls, controllers];
        if arr.is_null() {
            return;
        }
        let count: usize = msg_send![arr, count];
        let ds_cls = Class::get("GCDualSenseGamepad");
        let xb_cls = Class::get("GCXboxGamepad");

        for i in 0..count {
            let ctrl: *mut Object = msg_send![arr, objectAtIndex: i];
            if ctrl.is_null() {
                continue;
            }
            let vendor_ns: *mut Object = msg_send![ctrl, vendorName];
            let cat_ns: *mut Object = msg_send![ctrl, productCategory];
            let mut name = nsstring_to_string(vendor_ns);
            let category = nsstring_to_string(cat_ns);
            if name.is_empty() {
                name = if category.is_empty() {
                    "Game Controller".to_string()
                } else {
                    category.clone()
                };
            }

            let ext: *mut Object = msg_send![ctrl, extendedGamepad];
            let mut snap = GamepadSnapshot::default();
            if !ext.is_null() {
                let dpad: *mut Object = msg_send![ext, dpad];
                if !dpad.is_null() {
                    let left: *mut Object = msg_send![dpad, left];
                    let right: *mut Object = msg_send![dpad, right];
                    let up: *mut Object = msg_send![dpad, up];
                    let down: *mut Object = msg_send![dpad, down];
                    snap.dpad_left = btn_pressed(left);
                    snap.dpad_right = btn_pressed(right);
                    snap.dpad_up = btn_pressed(up);
                    snap.dpad_down = btn_pressed(down);
                }

                let lstick: *mut Object = msg_send![ext, leftThumbstick];
                if !lstick.is_null() {
                    let xaxis: *mut Object = msg_send![lstick, xAxis];
                    let yaxis: *mut Object = msg_send![lstick, yAxis];
                    snap.stick_x = axis_value(xaxis);
                    snap.stick_y = axis_value(yaxis);
                }

                let btn_a: *mut Object = msg_send![ext, buttonA];
                let btn_b: *mut Object = msg_send![ext, buttonB];
                let btn_x: *mut Object = msg_send![ext, buttonX];
                let btn_y: *mut Object = msg_send![ext, buttonY];
                let l1: *mut Object = msg_send![ext, leftShoulder];
                let r1: *mut Object = msg_send![ext, rightShoulder];
                let l2: *mut Object = msg_send![ext, leftTrigger];
                let r2: *mut Object = msg_send![ext, rightTrigger];
                let menu: *mut Object = msg_send![ext, buttonMenu];

                snap.south = btn_pressed(btn_a);
                snap.east = btn_pressed(btn_b);
                snap.west = btn_pressed(btn_x);
                snap.north = btn_pressed(btn_y);
                snap.l1 = btn_pressed(l1);
                snap.r1 = btn_pressed(r1);
                snap.l2 = btn_pressed(l2) || btn_value(l2) > 0.35;
                snap.r2 = btn_pressed(r2) || btn_value(r2) > 0.35;
                snap.start = btn_pressed(menu);

                let has_opt: BOOL = msg_send![ext, respondsToSelector: sel!(buttonOptions)];
                if has_opt != NO {
                    let opt: *mut Object = msg_send![ext, buttonOptions];
                    snap.select = btn_pressed(opt);
                }
                let has_home: BOOL = msg_send![ext, respondsToSelector: sel!(buttonHome)];
                if has_home != NO {
                    let home: *mut Object = msg_send![ext, buttonHome];
                    snap.home = btn_pressed(home);
                }
                let has_l3: BOOL = msg_send![ext, respondsToSelector: sel!(leftThumbstickButton)];
                if has_l3 != NO {
                    let l3: *mut Object = msg_send![ext, leftThumbstickButton];
                    snap.l3 = btn_pressed(l3);
                }
                let has_r3: BOOL = msg_send![ext, respondsToSelector: sel!(rightThumbstickButton)];
                if has_r3 != NO {
                    let r3: *mut Object = msg_send![ext, rightThumbstickButton];
                    snap.r3 = btn_pressed(r3);
                }

                if let Some(ds) = ds_cls {
                    let is_ds: BOOL = msg_send![ext, isKindOfClass: ds];
                    if is_ds != NO {
                        let has_tp: BOOL = msg_send![ext, respondsToSelector: sel!(touchpadButton)];
                        if has_tp != NO {
                            let tp: *mut Object = msg_send![ext, touchpadButton];
                            snap.touchpad = btn_pressed(tp);
                        }
                    }
                }
                if let Some(xb) = xb_cls {
                    let is_xb: BOOL = msg_send![ext, isKindOfClass: xb];
                    if is_xb != NO {
                        let has_sh: BOOL = msg_send![ext, respondsToSelector: sel!(buttonShare)];
                        if has_sh != NO {
                            let sh: *mut Object = msg_send![ext, buttonShare];
                            snap.share = btn_pressed(sh);
                        }
                    }
                }
            } else {
                let micro: *mut Object = msg_send![ctrl, microGamepad];
                if micro.is_null() {
                    continue;
                }
                let dpad: *mut Object = msg_send![micro, dpad];
                if !dpad.is_null() {
                    let left: *mut Object = msg_send![dpad, left];
                    let right: *mut Object = msg_send![dpad, right];
                    snap.dpad_left = btn_pressed(left);
                    snap.dpad_right = btn_pressed(right);
                }
                let btn_a: *mut Object = msg_send![micro, buttonA];
                let btn_x: *mut Object = msg_send![micro, buttonX];
                let menu: *mut Object = msg_send![micro, buttonMenu];
                snap.south = btn_pressed(btn_a);
                snap.west = btn_pressed(btn_x);
                snap.start = btn_pressed(menu);
            }

            let detected_kind = detect_controller_kind(&name, &category, None);
            out.push(ControllerInfo {
                name,
                category,
                backend: "GameController",
                vendor_id: None,
                detected_kind,
                state: snap,
            });
        }
    }

    unsafe fn create_hid_gamepad_manager() -> IOHIDManagerRef {
        let mgr = IOHIDManagerCreate(ptr::null(), K_IO_HID_OPTIONS_NONE);
        if mgr.is_null() {
            return ptr::null_mut();
        }

        let k_usage_page = cf_str("DeviceUsagePage");
        let k_usage = cf_str("DeviceUsage");
        let page_num_val: i32 = 0x01;
        let page_num = CFNumberCreate(
            ptr::null(),
            K_CF_NUMBER_SINT32_TYPE,
            (&raw const page_num_val).cast(),
        );

        let usages: [i32; 3] = [0x04, 0x05, 0x08];
        let mut dicts = [ptr::null::<c_void>(); 3];
        for (idx, &u) in usages.iter().enumerate() {
            let u_num = CFNumberCreate(
                ptr::null(),
                K_CF_NUMBER_SINT32_TYPE,
                (&raw const u).cast(),
            );
            let keys = [k_usage_page, k_usage];
            let vals = [page_num, u_num];
            dicts[idx] = CFDictionaryCreate(
                ptr::null(),
                keys.as_ptr(),
                vals.as_ptr(),
                2,
                (&raw const kCFTypeDictionaryKeyCallBacks).cast(),
                (&raw const kCFTypeDictionaryValueCallBacks).cast(),
            );
            CFRelease(u_num);
        }

        let matching_arr = CFArrayCreate(
            ptr::null(),
            dicts.as_ptr(),
            dicts.len() as isize,
            (&raw const kCFTypeArrayCallBacks).cast(),
        );
        IOHIDManagerSetDeviceMatchingMultiple(mgr, matching_arr);

        for d in dicts {
            CFRelease(d);
        }
        CFRelease(matching_arr);
        CFRelease(page_num);
        CFRelease(k_usage_page);
        CFRelease(k_usage);

        IOHIDManagerScheduleWithRunLoop(mgr, CFRunLoopGetCurrent(), kCFRunLoopDefaultMode);
        let rc = IOHIDManagerOpen(mgr, K_IO_HID_OPTIONS_NONE);
        if rc != 0 {
            CFRelease(mgr);
            return ptr::null_mut();
        }
        mgr
    }

    unsafe fn hid_prop_string(dev: IOHIDDeviceRef, key: CFStringRef) -> Option<String> {
        let val = IOHIDDeviceGetProperty(dev, key);
        if val.is_null() || CFGetTypeID(val) != CFStringGetTypeID() {
            return None;
        }
        let mut buf = [0 as c_char; 256];
        if CFStringGetCString(val, buf.as_mut_ptr(), buf.len() as isize, K_CF_STRING_ENCODING_UTF8) != 0 {
            Some(CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned())
        } else {
            None
        }
    }

    unsafe fn hid_prop_i32(dev: IOHIDDeviceRef, key: CFStringRef) -> Option<i32> {
        let val = IOHIDDeviceGetProperty(dev, key);
        if val.is_null() || CFGetTypeID(val) != CFNumberGetTypeID() {
            return None;
        }
        let mut num = 0i32;
        if CFNumberGetValue(val, K_CF_NUMBER_SINT32_TYPE, (&raw mut num).cast()) != 0 {
            Some(num)
        } else {
            None
        }
    }

    unsafe fn poll_raw_hid_controllers(
        mgr: IOHIDManagerRef,
        key_vendor_id: CFStringRef,
        key_product: CFStringRef,
        out: &mut Vec<ControllerInfo>,
    ) {
        let set = IOHIDManagerCopyDevices(mgr);
        if set.is_null() {
            return;
        }
        let gc_cls = Class::get("GCController");
        let supports_hid = gc_cls
            .map(|c| {
                let r: BOOL = msg_send![c, respondsToSelector: sel!(supportsHIDDevice:)];
                r != NO
            })
            .unwrap_or(false);

        let count = CFSetGetCount(set);
        if count > 0 {
            let mut devs = vec![ptr::null::<c_void>(); count as usize];
            CFSetGetValues(set, devs.as_mut_ptr());
            for dev_ptr in devs {
                let dev = dev_ptr as IOHIDDeviceRef;
                if dev.is_null() {
                    continue;
                }
                if supports_hid {
                    if let Some(c) = gc_cls {
                        let managed: BOOL = msg_send![c, supportsHIDDevice: dev];
                        if managed != NO {
                            continue;
                        }
                    }
                }

                let elems = IOHIDDeviceCopyMatchingElements(dev, ptr::null(), 0);
                if elems.is_null() {
                    continue;
                }
                let elem_count = CFArrayGetCount(elems);
                let mut buttons = [false; 20];
                let mut max_btn_usage = 0u32;
                let mut snap = GamepadSnapshot::default();

                for idx in 0..elem_count {
                    let elem = CFArrayGetValueAtIndex(elems, idx) as IOHIDElementRef;
                    if elem.is_null() {
                        continue;
                    }
                    let etype = IOHIDElementGetType(elem);
                    if !(1..=3).contains(&etype) {
                        continue;
                    }
                    let mut val_ref: IOHIDValueRef = ptr::null_mut();
                    if IOHIDDeviceGetValue(dev, elem, &mut val_ref) != 0 || val_ref.is_null() {
                        continue;
                    }
                    let page = IOHIDElementGetUsagePage(elem);
                    let usage = IOHIDElementGetUsage(elem);
                    let raw = IOHIDValueGetIntegerValue(val_ref);

                    if page == 0x09 && (1..=20).contains(&usage) {
                        max_btn_usage = max_btn_usage.max(usage);
                        buttons[(usage - 1) as usize] = raw != 0;
                    } else if page == 0x01 {
                        let lmin = IOHIDElementGetLogicalMin(elem);
                        let lmax = IOHIDElementGetLogicalMax(elem);
                        match usage {
                            0x30 => {
                                if lmax > lmin {
                                    let norm = ((raw - lmin) as f32 / (lmax - lmin) as f32) * 2.0 - 1.0;
                                    snap.stick_x = norm.clamp(-1.0, 1.0);
                                }
                            }
                            0x31 => {
                                if lmax > lmin {
                                    let norm = ((raw - lmin) as f32 / (lmax - lmin) as f32) * 2.0 - 1.0;
                                    snap.stick_y = (-norm).clamp(-1.0, 1.0);
                                }
                            }
                            0x39 => {
                                let hat = raw - lmin;
                                if (0..=7).contains(&hat) {
                                    snap.dpad_up = matches!(hat, 0 | 1 | 7);
                                    snap.dpad_right = matches!(hat, 1 | 2 | 3);
                                    snap.dpad_down = matches!(hat, 3 | 4 | 5);
                                    snap.dpad_left = matches!(hat, 5 | 6 | 7);
                                }
                            }
                            _ => {}
                        }
                    }
                }
                CFRelease(elems);

                snap.south = buttons[0];
                snap.east = buttons[1];
                snap.west = buttons[2];
                snap.north = buttons[3];
                snap.l1 = buttons[4];
                snap.r1 = buttons[5];
                if max_btn_usage <= 8 {
                    snap.select = buttons[6];
                    snap.start = buttons[7];
                } else {
                    snap.l2 = buttons[6];
                    snap.r2 = buttons[7];
                    snap.select = buttons[8];
                    snap.start = buttons[9];
                    snap.l3 = buttons[10];
                    snap.r3 = buttons[11];
                    snap.home = buttons[12];
                    snap.touchpad = buttons[13];
                }

                let name = hid_prop_string(dev, key_product)
                    .unwrap_or_else(|| "Generic USB HID Gamepad".to_string());
                let vendor_id = hid_prop_i32(dev, key_vendor_id).map(|v| v as u32);
                let detected_kind = detect_controller_kind(&name, "HID Gamepad", vendor_id);
                out.push(ControllerInfo {
                    name,
                    category: "USB/BT HID".to_string(),
                    backend: "IOHID",
                    vendor_id,
                    detected_kind,
                    state: snap,
                });
            }
        }
        CFRelease(set);
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use super::{detect_controller_kind, ControllerInfo, DetectedKind, GamepadSnapshot};
    use std::ffi::{c_char, c_void, CStr};

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct XInputGamepad {
        buttons: u16,
        left_trigger: u8,
        right_trigger: u8,
        thumb_lx: i16,
        thumb_ly: i16,
        thumb_rx: i16,
        thumb_ry: i16,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct XInputState {
        packet_number: u32,
        gamepad: XInputGamepad,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct JoyInfoEx {
        size: u32,
        flags: u32,
        xpos: u32,
        ypos: u32,
        zpos: u32,
        rpos: u32,
        upos: u32,
        vpos: u32,
        buttons: u32,
        button_number: u32,
        pov: u32,
        reserved1: u32,
        reserved2: u32,
    }

    impl Default for JoyInfoEx {
        fn default() -> Self {
            Self {
                size: std::mem::size_of::<Self>() as u32,
                flags: 0x0000_00FF,
                xpos: 0,
                ypos: 0,
                zpos: 0,
                rpos: 0,
                upos: 0,
                vpos: 0,
                buttons: 0,
                button_number: 0,
                pov: 0xFFFF,
                reserved1: 0,
                reserved2: 0,
            }
        }
    }

    #[repr(C)]
    struct JoyCapsA {
        mid: u16,
        pid: u16,
        pname: [u8; 32],
        xmin: u32,
        xmax: u32,
        ymin: u32,
        ymax: u32,
        _rest: [u8; 352],
    }

    impl Default for JoyCapsA {
        fn default() -> Self {
            Self {
                mid: 0,
                pid: 0,
                pname: [0; 32],
                xmin: 0,
                xmax: 65535,
                ymin: 0,
                ymax: 65535,
                _rest: [0; 352],
            }
        }
    }

    type XInputGetStateFn = unsafe extern "system" fn(u32, *mut XInputState) -> u32;
    type JoyGetPosExFn = unsafe extern "system" fn(u32, *mut JoyInfoEx) -> u32;
    type JoyGetDevCapsAFn = unsafe extern "system" fn(usize, *mut JoyCapsA, u32) -> u32;

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryA(lp_lib_file_name: *const c_char) -> *mut c_void;
        fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const c_char) -> *mut c_void;
        fn FreeLibrary(h_lib_module: *mut c_void) -> i32;
    }

    pub struct WindowsControllerBackend {
        xinput_mod: *mut c_void,
        xinput_get_state: Option<XInputGetStateFn>,
        winmm_mod: *mut c_void,
        joy_get_pos_ex: Option<JoyGetPosExFn>,
        joy_get_dev_caps_a: Option<JoyGetDevCapsAFn>,
    }

    impl WindowsControllerBackend {
        pub fn new() -> Self {
            let mut xinput_mod = std::ptr::null_mut();
            for dll in [
                b"xinput1_4.dll\0".as_slice(),
                b"xinput1_3.dll\0",
                b"xinput9_1_0.dll\0",
            ] {
                let h = unsafe { LoadLibraryA(dll.as_ptr().cast()) };
                if !h.is_null() {
                    xinput_mod = h;
                    break;
                }
            }
            let xinput_get_state = if !xinput_mod.is_null() {
                let p = unsafe { GetProcAddress(xinput_mod, b"XInputGetState\0".as_ptr().cast()) };
                if p.is_null() {
                    None
                } else {
                    Some(unsafe { std::mem::transmute(p) })
                }
            } else {
                None
            };

            let winmm_mod = unsafe { LoadLibraryA(b"winmm.dll\0".as_ptr().cast()) };
            let (joy_get_pos_ex, joy_get_dev_caps_a) = if !winmm_mod.is_null() {
                let p_pos = unsafe { GetProcAddress(winmm_mod, b"joyGetPosEx\0".as_ptr().cast()) };
                let p_caps =
                    unsafe { GetProcAddress(winmm_mod, b"joyGetDevCapsA\0".as_ptr().cast()) };
                (
                    if p_pos.is_null() {
                        None
                    } else {
                        Some(unsafe { std::mem::transmute(p_pos) })
                    },
                    if p_caps.is_null() {
                        None
                    } else {
                        Some(unsafe { std::mem::transmute(p_caps) })
                    },
                )
            } else {
                (None, None)
            };

            Self {
                xinput_mod,
                xinput_get_state,
                winmm_mod,
                joy_get_pos_ex,
                joy_get_dev_caps_a,
            }
        }

        pub fn poll(&mut self) -> Vec<ControllerInfo> {
            let mut out = Vec::new();
            let mut have_xinput = false;

            if let Some(get_state) = self.xinput_get_state {
                for user in 0..4u32 {
                    let mut st = XInputState::default();
                    if unsafe { get_state(user, &mut st) } == 0 {
                        have_xinput = true;
                        let b = st.gamepad.buttons;
                        let snap = GamepadSnapshot {
                            stick_x: (st.gamepad.thumb_lx as f32 / 32767.0).clamp(-1.0, 1.0),
                            stick_y: (st.gamepad.thumb_ly as f32 / 32767.0).clamp(-1.0, 1.0),
                            dpad_up: (b & 0x0001) != 0,
                            dpad_down: (b & 0x0002) != 0,
                            dpad_left: (b & 0x0004) != 0,
                            dpad_right: (b & 0x0008) != 0,
                            start: (b & 0x0010) != 0,
                            select: (b & 0x0020) != 0,
                            l3: (b & 0x0040) != 0,
                            r3: (b & 0x0080) != 0,
                            l1: (b & 0x0100) != 0,
                            r1: (b & 0x0200) != 0,
                            l2: st.gamepad.left_trigger > 45,
                            r2: st.gamepad.right_trigger > 45,
                            south: (b & 0x1000) != 0,
                            east: (b & 0x2000) != 0,
                            west: (b & 0x4000) != 0,
                            north: (b & 0x8000) != 0,
                            home: false,
                            touchpad: false,
                            share: false,
                        };
                        out.push(ControllerInfo {
                            name: format!("Xbox Controller {}", user + 1),
                            category: "XInput".to_string(),
                            backend: "XInput",
                            vendor_id: Some(0x045E),
                            detected_kind: DetectedKind::Xbox,
                            state: snap,
                        });
                    }
                }
            }

            if let Some(joy_pos) = self.joy_get_pos_ex {
                for joy_id in 0..4u32 {
                    let mut info = JoyInfoEx::default();
                    if unsafe { joy_pos(joy_id, &mut info) } != 0 {
                        continue;
                    }
                    let mut caps = JoyCapsA::default();
                    let (vid, name) = if let Some(joy_caps) = self.joy_get_dev_caps_a {
                        if unsafe {
                            joy_caps(
                                joy_id as usize,
                                &mut caps,
                                std::mem::size_of::<JoyCapsA>() as u32,
                            )
                        } == 0
                        {
                            let end = caps
                                .pname
                                .iter()
                                .position(|&c| c == 0)
                                .unwrap_or(caps.pname.len());
                            let mut buf = Vec::with_capacity(end + 1);
                            buf.extend_from_slice(&caps.pname[..end]);
                            buf.push(0);
                            let pname = CStr::from_bytes_with_nul(&buf)
                                .map(|s| s.to_string_lossy().into_owned())
                                .unwrap_or_else(|_| format!("Gamepad {}", joy_id + 1));
                            (caps.mid as u32, pname)
                        } else {
                            (0, format!("Gamepad {}", joy_id + 1))
                        }
                    } else {
                        (0, format!("Gamepad {}", joy_id + 1))
                    };

                    if have_xinput && vid == 0x045E {
                        continue;
                    }

                    let vendor_opt = if vid != 0 { Some(vid) } else { None };
                    let detected_kind = detect_controller_kind(&name, "WinMM HID", vendor_opt);
                    let btn = |idx: u32| (info.buttons & (1u32 << idx)) != 0;

                    let span_x = (caps.xmax.saturating_sub(caps.xmin)).max(1) as f32;
                    let span_y = (caps.ymax.saturating_sub(caps.ymin)).max(1) as f32;
                    let stick_x = (((info.xpos.saturating_sub(caps.xmin)) as f32 / span_x) * 2.0
                        - 1.0)
                        .clamp(-1.0, 1.0);
                    let stick_y = (-(((info.ypos.saturating_sub(caps.ymin)) as f32 / span_y) * 2.0
                        - 1.0))
                        .clamp(-1.0, 1.0);

                    let (dpad_up, dpad_right, dpad_down, dpad_left) = if info.pov < 36000 {
                        let hat = (info.pov / 4500) as i32;
                        (
                            matches!(hat, 0 | 1 | 7),
                            matches!(hat, 1 | 2 | 3),
                            matches!(hat, 3 | 4 | 5),
                            matches!(hat, 5 | 6 | 7),
                        )
                    } else {
                        (false, false, false, false)
                    };

                    let mut snap = GamepadSnapshot {
                        stick_x,
                        stick_y,
                        dpad_left,
                        dpad_right,
                        dpad_up,
                        dpad_down,
                        ..Default::default()
                    };

                    match detected_kind {
                        DetectedKind::Ps5 => {
                            snap.west = btn(0);
                            snap.south = btn(1);
                            snap.east = btn(2);
                            snap.north = btn(3);
                            snap.l1 = btn(4);
                            snap.r1 = btn(5);
                            snap.l2 = btn(6);
                            snap.r2 = btn(7);
                            snap.select = btn(8);
                            snap.start = btn(9);
                            snap.l3 = btn(10);
                            snap.r3 = btn(11);
                            snap.home = btn(12);
                            snap.touchpad = btn(13);
                        }
                        DetectedKind::Xbox | DetectedKind::Generic => {
                            snap.south = btn(0);
                            snap.east = btn(1);
                            snap.west = btn(2);
                            snap.north = btn(3);
                            snap.l1 = btn(4);
                            snap.r1 = btn(5);
                            snap.l2 = btn(6);
                            snap.r2 = btn(7);
                            snap.select = btn(8) || btn(6);
                            snap.start = btn(9) || btn(7);
                            snap.l3 = btn(10);
                            snap.r3 = btn(11);
                            snap.home = btn(12);
                        }
                    }

                    out.push(ControllerInfo {
                        name,
                        category: "WinMM".to_string(),
                        backend: "WinMM",
                        vendor_id: vendor_opt,
                        detected_kind,
                        state: snap,
                    });
                }
            }

            out
        }
    }

    impl Drop for WindowsControllerBackend {
        fn drop(&mut self) {
            unsafe {
                if !self.xinput_mod.is_null() {
                    FreeLibrary(self.xinput_mod);
                }
                if !self.winmm_mod.is_null() {
                    FreeLibrary(self.winmm_mod);
                }
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::{detect_controller_kind, ControllerInfo, DetectedKind, GamepadSnapshot};
    use std::ffi::{c_char, c_void};
    use std::fs;
    use std::time::{Duration, Instant};

    const MAX_JS_SLOTS: usize = 4;
    const O_RDONLY: i32 = 0;
    const O_NONBLOCK: i32 = 0o4000;
    const JS_EVENT_BUTTON: u8 = 0x01;
    const JS_EVENT_AXIS: u8 = 0x02;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct JsEvent {
        time: u32,
        value: i16,
        event_type: u8,
        number: u8,
    }

    extern "C" {
        fn open(path: *const c_char, oflag: i32, ...) -> i32;
        fn read(fd: i32, buf: *mut c_void, count: usize) -> isize;
        fn close(fd: i32) -> i32;
    }

    struct JsSlot {
        fd: i32,
        name: String,
        vendor_id: Option<u32>,
        detected_kind: DetectedKind,
        state: GamepadSnapshot,
    }

    impl Drop for JsSlot {
        fn drop(&mut self) {
            if self.fd >= 0 {
                unsafe {
                    close(self.fd);
                }
            }
        }
    }

    fn read_sysfs_hex(path: &str) -> Option<u32> {
        fs::read_to_string(path)
            .ok()
            .and_then(|s| u32::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok())
    }

    fn open_slot(slot_idx: usize) -> Option<JsSlot> {
        let dev_path = format!("/dev/input/js{slot_idx}\0");
        let fd = unsafe { open(dev_path.as_ptr().cast(), O_RDONLY | O_NONBLOCK) };
        if fd < 0 {
            return None;
        }
        let sys_base = format!("/sys/class/input/js{slot_idx}/device");
        let name = fs::read_to_string(format!("{sys_base}/name"))
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|_| format!("Linux Gamepad {slot_idx}"));
        let vendor_id = read_sysfs_hex(&format!("{sys_base}/id/vendor"));
        let detected_kind = detect_controller_kind(&name, "Linux evdev/js", vendor_id);

        Some(JsSlot {
            fd,
            name,
            vendor_id,
            detected_kind,
            state: GamepadSnapshot::default(),
        })
    }

    fn apply_button(slot: &mut JsSlot, number: u8, down: bool) {
        let s = &mut slot.state;
        match slot.detected_kind {
            DetectedKind::Ps5 => match number {
                0 => s.south = down,
                1 => s.east = down,
                2 => s.north = down,
                3 => s.west = down,
                4 => s.l1 = down,
                5 => s.r1 = down,
                6 => s.l2 = down,
                7 => s.r2 = down,
                8 => s.select = down,
                9 => s.start = down,
                10 => s.home = down,
                11 => s.l3 = down,
                12 => s.r3 = down,
                13 => s.touchpad = down,
                _ => {}
            },
            DetectedKind::Xbox => match number {
                0 => s.south = down,
                1 => s.east = down,
                2 => s.west = down,
                3 => s.north = down,
                4 => s.l1 = down,
                5 => s.r1 = down,
                6 => s.select = down,
                7 => s.start = down,
                8 => s.home = down,
                9 => s.l3 = down,
                10 => s.r3 = down,
                11 => s.share = down,
                _ => {}
            },
            DetectedKind::Generic => match number {
                0 => s.south = down,
                1 => s.east = down,
                2 => s.west = down,
                3 => s.north = down,
                4 => s.l1 = down,
                5 => s.r1 = down,
                6 => s.l2 = down,
                7 => s.r2 = down,
                8 => s.select = down,
                9 => s.start = down,
                10 => s.l3 = down,
                11 => s.r3 = down,
                12 => s.home = down,
                _ => {}
            },
        }
    }

    fn apply_axis(slot: &mut JsSlot, number: u8, value: i16) {
        let norm = (value as f32 / 32767.0).clamp(-1.0, 1.0);
        let s = &mut slot.state;
        match number {
            0 => s.stick_x = norm,
            1 => s.stick_y = -norm,
            2 if slot.detected_kind == DetectedKind::Xbox => s.l2 = value > -10000,
            5 if slot.detected_kind == DetectedKind::Xbox => s.r2 = value > -10000,
            6 => {
                s.dpad_left = value < -16000;
                s.dpad_right = value > 16000;
            }
            7 => {
                s.dpad_up = value < -16000;
                s.dpad_down = value > 16000;
            }
            _ => {}
        }
    }

    pub struct LinuxControllerBackend {
        slots: [Option<JsSlot>; MAX_JS_SLOTS],
        last_scan: Instant,
    }

    impl LinuxControllerBackend {
        pub fn new() -> Self {
            Self {
                slots: [None, None, None, None],
                last_scan: Instant::now() - Duration::from_secs(5),
            }
        }

        pub fn poll(&mut self) -> Vec<ControllerInfo> {
            if self.last_scan.elapsed() >= Duration::from_millis(500) {
                self.last_scan = Instant::now();
                for i in 0..MAX_JS_SLOTS {
                    if self.slots[i].is_none() {
                        self.slots[i] = open_slot(i);
                    }
                }
            }

            let mut out = Vec::new();
            for i in 0..MAX_JS_SLOTS {
                let mut disconnected = false;
                if let Some(slot) = self.slots[i].as_mut() {
                    let mut ev = JsEvent::default();
                    loop {
                        let n = unsafe {
                            read(
                                slot.fd,
                                (&raw mut ev).cast(),
                                std::mem::size_of::<JsEvent>(),
                            )
                        };
                        if n == std::mem::size_of::<JsEvent>() as isize {
                            match ev.event_type & !0x80 {
                                JS_EVENT_BUTTON => apply_button(slot, ev.number, ev.value != 0),
                                JS_EVENT_AXIS => apply_axis(slot, ev.number, ev.value),
                                _ => {}
                            }
                        } else if n == 0 {
                            disconnected = true;
                            break;
                        } else {
                            let errno =
                                std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
                            if errno != 11 {
                                disconnected = true;
                            }
                            break;
                        }
                    }
                    if !disconnected {
                        out.push(ControllerInfo {
                            name: slot.name.clone(),
                            category: "Linux Joystick".to_string(),
                            backend: "evdev/js",
                            vendor_id: slot.vendor_id,
                            detected_kind: slot.detected_kind,
                            state: slot.state.clone(),
                        });
                    }
                }
                if disconnected {
                    self.slots[i] = None;
                }
            }
            out
        }
    }
}
