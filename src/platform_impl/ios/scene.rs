//! Support for UIKit's scene-based life cycle, after winit PR #4888.
//!
//! An application opts into it with a `UIApplicationSceneManifest` in its `Info.plist`, which
//! applications built with the iOS 27 SDK must do. UIKit then connects a [`UIWindowScene`] after
//! the application has finished launching, and only windows that belong to a scene are shown.
//!
//! Winit observes the scene notifications instead of providing a scene delegate, so that the
//! application is free to name its own delegate in the manifest.

use std::cell::RefCell;
use std::sync::OnceLock;

use objc2::rc::{Retained, Weak};
use objc2::{msg_send, ClassType};
use objc2_core_foundation::CGRect;
use objc2_foundation::{ns_string, MainThreadMarker, NSBundle, NSString};
use objc2_ui_kit::{
    UIApplication, UIApplicationState, UICoordinateSpace, UIScreen, UIWindowScene,
    UIWindowSceneSessionRoleApplication,
};

use super::app_state::{self, EventWrapper};
use super::window::WinitUIWindow;
use crate::event::{Event, WindowEvent};
use crate::window::WindowId as RootWindowId;

thread_local! {
    /// Windows that belong to no scene, because none was connected when they were created, or
    /// because their scene disconnected. They are placed in the next scene that connects, and
    /// sized to it if they covered their screen or scene. Whether a window covered its
    /// disconnected scene is kept, as the frame of a window without a scene can't tell.
    static WINDOWS_WITHOUT_SCENE: RefCell<Vec<(Weak<WinitUIWindow>, bool)>> =
        const { RefCell::new(Vec::new()) };
}

/// Whether the application declares a `UIApplicationSceneManifest` in its `Info.plist`, and thus
/// uses the scene-based life cycle.
///
/// Without it, UIKit still places windows in a scene it manages itself, which winit leaves alone.
pub(crate) fn uses_scenes() -> bool {
    static USES_SCENES: OnceLock<bool> = OnceLock::new();
    *USES_SCENES.get_or_init(|| {
        NSBundle::mainBundle()
            .objectForInfoDictionaryKey(ns_string!("UIApplicationSceneManifest"))
            .is_some()
    })
}

/// The connected scene that new windows are placed in, if the application uses scenes.
pub(crate) fn application_scene() -> Option<Retained<UIWindowScene>> {
    if !uses_scenes() {
        return None;
    }
    // Nil before `UIApplicationMain`, when no scene is connected yet.
    let application: Option<Retained<UIApplication>> =
        unsafe { msg_send![UIApplication::class(), sharedApplication] };
    application?
        .connectedScenes()
        .iter()
        .filter_map(|scene| scene.downcast::<UIWindowScene>().ok())
        .find(|scene| is_application_scene(scene))
}

/// Whether `scene` shows the application's windows.
///
/// The system may connect scenes of its own, for example an iOS application running on macOS gets
/// one with the role `FUWindowSceneSessionRoleSystemUI`. Windows placed in those never appear.
pub(crate) fn is_application_scene(scene: &UIWindowScene) -> bool {
    let application_role: &NSString = unsafe { UIWindowSceneSessionRoleApplication };
    *scene.session().role() == *application_role
}

/// The area that a window in `scene`, or on `screen` without scenes, can cover. A scene may be
/// smaller than its screen, for example in Split View or Stage Manager.
pub(crate) fn available_bounds(scene: Option<&UIWindowScene>, screen: &UIScreen) -> CGRect {
    match scene {
        // `effectiveGeometry` needs iOS 16.
        #[allow(deprecated)]
        Some(scene) => scene.coordinateSpace().bounds(),
        None => screen.bounds(),
    }
}

/// Remembers `window`, created without a scene, to place it in the next scene that connects.
pub(crate) fn add_window_without_scene(window: &WinitUIWindow) {
    push_window_without_scene(window, false);
}

fn push_window_without_scene(window: &WinitUIWindow, covered_scene: bool) {
    WINDOWS_WITHOUT_SCENE.with(|windows| {
        let mut windows = windows.borrow_mut();
        match windows.iter_mut().find(|(waiting, _)| waiting.load().as_deref() == Some(window)) {
            Some((_, covered)) => *covered |= covered_scene,
            None => windows.push((Weak::new(window), covered_scene)),
        }
    });
}

/// The live windows waiting for a scene.
pub(crate) fn windows_without_scene() -> Vec<Retained<WinitUIWindow>> {
    WINDOWS_WITHOUT_SCENE
        .with(|windows| windows.borrow().iter().filter_map(|(window, _)| window.load()).collect())
}

pub(crate) fn scene_will_connect(mtm: MainThreadMarker, scene: &UIWindowScene) {
    let windows = WINDOWS_WITHOUT_SCENE.with(|windows| windows.take());
    let mut shown = Vec::new();
    for (window, covered_scene) in windows {
        let Some(window) = window.load() else { continue };
        // The app may have made the window cover its screen while it waited.
        let covers = covered_scene || is_covering(&window, None);
        window.setWindowScene(Some(scene));
        // The new scene may differ in size.
        if covers {
            window.setFrame(available_bounds(Some(scene), &scene.screen()));
        }
        // Winit shows its windows when creating them, but that has no effect without a scene.
        if !window.isHidden() {
            window.makeKeyAndVisible();
            shown.push(window);
        }
    }

    // Waiting windows got `Occluded(true)` if the app went to the background meanwhile.
    if UIApplication::sharedApplication(mtm).applicationState() != UIApplicationState::Background {
        let events = shown.iter().map(|window| {
            EventWrapper::StaticEvent(Event::WindowEvent {
                window_id: RootWindowId(window.id()),
                event: WindowEvent::Occluded(false),
            })
        });
        app_state::handle_nonuser_events(mtm, events);
    }
}

pub(crate) fn scene_did_disconnect(scene: &UIWindowScene) {
    for window in scene.windows() {
        if let Ok(window) = window.downcast::<WinitUIWindow>() {
            let covers = is_covering(&window, Some(scene));
            push_window_without_scene(&window, covers);
        }
    }
}

/// Whether `window` covers `scene`, or its screen.
fn is_covering(window: &WinitUIWindow, scene: Option<&UIWindowScene>) -> bool {
    let frame = window.frame();
    let screen = window.screen();
    frame == screen.bounds()
        || scene.is_some_and(|scene| frame == available_bounds(Some(scene), &screen))
}
