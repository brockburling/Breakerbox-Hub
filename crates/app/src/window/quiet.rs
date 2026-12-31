//! Running the window, and leaving the processor alone while it can't be
//! seen.
//!
//! When a frame is due, eframe asks Windows to have the window drawn and
//! keeps its loop turning until that happens. A window behind others (a
//! game, say) is never asked to draw, so the loop turned on and on. Here
//! it sleeps instead: Windows wakes it the moment the window is to be
//! drawn, or anything else happens.

use eframe::{EframeWinitApplication, UserEvent};
use std::cell::RefCell;
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, DeviceId, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::platform::run_on_demand::EventLoopExtRunOnDemand;
use winit::window::WindowId;

struct Quiet<'a>(EframeWinitApplication<'a>);

impl ApplicationHandler<UserEvent> for Quiet<'_> {
    fn resumed(&mut self, turning: &ActiveEventLoop) {
        self.0.resumed(turning);
    }

    fn window_event(&mut self, turning: &ActiveEventLoop, window: WindowId, event: WindowEvent) {
        self.0.window_event(turning, window, event);
    }

    fn new_events(&mut self, turning: &ActiveEventLoop, cause: StartCause) {
        self.0.new_events(turning, cause);
    }

    fn user_event(&mut self, turning: &ActiveEventLoop, event: UserEvent) {
        self.0.user_event(turning, event);
    }

    fn device_event(&mut self, turning: &ActiveEventLoop, device: DeviceId, event: DeviceEvent) {
        self.0.device_event(turning, device, event);
    }

    /// The last word before each wait.
    fn about_to_wait(&mut self, turning: &ActiveEventLoop) {
        self.0.about_to_wait(turning);
        if turning.control_flow() == ControlFlow::Poll {
            turning.set_control_flow(ControlFlow::Wait);
        }
    }

    fn suspended(&mut self, turning: &ActiveEventLoop) {
        self.0.suspended(turning);
    }

    fn exiting(&mut self, turning: &ActiveEventLoop) {
        self.0.exiting(turning);
    }

    fn memory_warning(&mut self, turning: &ActiveEventLoop) {
        self.0.memory_warning(turning);
    }
}

/// Opens the window and stays until it has been closed. It can be called
/// again and again: a program has one loop for all its windows.
pub(super) fn run(name: &str, options: eframe::NativeOptions, make: eframe::AppCreator<'_>) -> Result<(), String> {
    thread_local!(static TURNING: RefCell<Option<EventLoop<UserEvent>>> = const { RefCell::new(None) });
    TURNING.with(|kept| {
        let mut kept = kept.borrow_mut();
        if kept.is_none() {
            *kept = Some(EventLoop::<UserEvent>::with_user_event().build().map_err(|err| err.to_string())?);
        }
        let Some(turning) = kept.as_mut() else { return Ok(()) };
        let mut window = Quiet(eframe::create_native(name, options, make, turning));
        turning.run_app_on_demand(&mut window).map_err(|err| err.to_string())
    })
}
