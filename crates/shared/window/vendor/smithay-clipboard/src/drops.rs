//! Receive copy-only URI drops on the same wl_data_device as the clipboard.
#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::io::{self, Error, ErrorKind, Read};
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, Weak};
use std::time::Duration;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use sctk::data_device_manager::data_device::{DataDeviceData, DataDeviceHandler};
use sctk::data_device_manager::data_offer::DragOffer;
use sctk::reexports::calloop::timer::{TimeoutAction, Timer};
use sctk::reexports::calloop::{PostAction, RegistrationToken};
use sctk::reexports::client::protocol::wl_data_device::WlDataDevice;
use sctk::reexports::client::protocol::wl_data_device_manager::DndAction;
use sctk::reexports::client::protocol::wl_surface::WlSurface;
use sctk::reexports::client::{Connection, Proxy, QueueHandle};

use crate::state::{State, set_non_blocking};

const MIME: &str = "text/uri-list";
const MAX_BYTES: usize = 16 * 1024 * 1024;

// egui-winit owns the clipboard. Match the application's window to events on
// its worker by wl_surface identity. The pointer is never dereferenced.
static TARGETS: LazyLock<Mutex<HashMap<usize, Weak<Target>>>> = LazyLock::new(Mutex::default);

struct Target {
    hovering: AtomicUsize,
    wake: Box<dyn Fn() + Send + Sync>,
    pending: Mutex<Option<io::Result<String>>>,
}

/// A subscription to URI-list hover and completed drops on a live Wayland window.
pub struct UriDrops {
    surface: usize,
    target: Arc<Target>,
}

impl UriDrops {
    pub fn attach(
        window: &impl HasWindowHandle,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Option<Self> {
        let RawWindowHandle::Wayland(handle) = window.window_handle().ok()?.as_raw() else {
            return None;
        };
        Some(Self::subscribe(handle.surface.as_ptr() as usize, wake))
    }

    fn subscribe(surface: usize, wake: impl Fn() + Send + Sync + 'static) -> Self {
        let target = Arc::new(Target {
            hovering: AtomicUsize::new(0),
            wake: Box::new(wake),
            pending: Mutex::default(),
        });
        TARGETS
            .lock()
            .unwrap()
            .insert(surface, Arc::downgrade(&target));
        Self { surface, target }
    }

    pub fn hovering(&self) -> bool {
        self.target.hovering.load(Ordering::Acquire) != 0
    }

    pub fn take(&self) -> Option<io::Result<String>> {
        self.target.pending.lock().unwrap().take()
    }
}

impl Drop for UriDrops {
    fn drop(&mut self) {
        // A replacement window may already have registered the same surface address.
        let mut targets = TARGETS.lock().unwrap();
        if targets
            .get(&self.surface)
            .is_some_and(|current| current.ptr_eq(&Arc::downgrade(&self.target)))
        {
            targets.remove(&self.surface);
        }
    }
}

fn target_for(offer: &DragOffer) -> Option<Arc<Target>> {
    let surface = offer.surface.id().as_ptr() as usize;
    TARGETS.lock().unwrap().get(&surface)?.upgrade()
}

fn drag(device: &WlDataDevice) -> Option<DragOffer> {
    device.data::<DataDeviceData>()?.drag_offer()
}

// SCTK clears the offer before leave. Remember its original subscription
// per seat so a new window or profile cannot inherit an in-progress drag.
#[derive(Debug, Default)]
pub(crate) struct Hover(Weak<Target>);

impl Hover {
    fn enter(&mut self, target: &Arc<Target>) {
        if self.0.ptr_eq(&Arc::downgrade(target)) {
            return;
        }
        self.leave();
        self.0 = Arc::downgrade(target);
        if target.hovering.fetch_add(1, Ordering::AcqRel) == 0 {
            (target.wake)();
        }
    }

    fn leave(&mut self) -> Option<Arc<Target>> {
        let target = std::mem::take(&mut self.0).upgrade()?;
        if target.hovering.fetch_sub(1, Ordering::AcqRel) == 1 {
            (target.wake)();
        }
        Some(target)
    }
}

impl Drop for Hover {
    fn drop(&mut self) {
        self.leave();
    }
}

impl State {
    fn drag_hover(&mut self, device: &WlDataDevice) -> Option<&mut Hover> {
        self.hover(device.data::<DataDeviceData>()?.seat())
    }
}

fn accept_uris(offer: &DragOffer) {
    offer.accept_mime_type(offer.serial, Some(MIME.into()));
    offer.set_actions(DndAction::Copy, DndAction::Copy);
}

impl DataDeviceHandler for State {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        device: &WlDataDevice,
        _: f64,
        _: f64,
        _: &WlSurface,
    ) {
        let Some(hover) = self.drag_hover(device) else {
            return;
        };
        let Some(offer) = drag(device) else {
            hover.leave();
            return;
        };
        if let Some(target) = target_for(&offer)
            .filter(|_| offer.with_mime_types(|types| types.iter().any(|t| t == MIME)))
        {
            hover.enter(&target);
            accept_uris(&offer);
        } else {
            hover.leave();
            offer.accept_mime_type(offer.serial, None);
        }
    }

    fn motion(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        device: &WlDataDevice,
        _: f64,
        _: f64,
    ) {
        // A late rejection from the previous surface can clear Mutter's
        // selected action after enter. Reaffirm the current target on motion.
        if let Some(offer) = drag(device) {
            if self
                .drag_hover(device)
                .and_then(|h| h.0.upgrade())
                .is_some()
            {
                accept_uris(&offer);
            } else {
                offer.accept_mime_type(offer.serial, None);
            }
        }
    }

    fn drop_performed(&mut self, _: &Connection, _: &QueueHandle<Self>, device: &WlDataDevice) {
        let target = self.drag_hover(device).and_then(Hover::leave);
        let Some(offer) = drag(device) else { return };
        let Some(target) = target else {
            offer.destroy();
            return;
        };
        if (offer.inner().version() >= 3 && offer.selected_action != DndAction::Copy)
            || !offer.with_mime_types(|types| types.iter().any(|t| t == MIME))
        {
            offer.destroy();
            return;
        }
        // Keep only the latest pending open request.
        if let Some(old) = self.transfer.take() {
            self.loop_handle.remove(old.reader);
            self.loop_handle.remove(old.timer);
            if old.offer.inner().is_alive() {
                old.offer.destroy();
            }
        }
        match self.receive_uris(&offer) {
            Ok((reader, timer)) => {
                self.transfer = Some(Transfer {
                    reader,
                    timer,
                    offer,
                    target: Arc::downgrade(&target),
                })
            }
            Err(e) => complete(offer, &Arc::downgrade(&target), Err(e)),
        }
    }

    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, device: &WlDataDevice) {
        if let Some(hover) = self.drag_hover(device) {
            hover.leave();
        }
    }
    fn selection(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {}
}

pub(crate) struct Transfer {
    reader: RegistrationToken,
    timer: RegistrationToken,
    offer: DragOffer,
    target: Weak<Target>,
}

fn complete(offer: DragOffer, target: &Weak<Target>, result: io::Result<String>) {
    if offer.inner().is_alive() {
        if result.is_ok() {
            offer.finish();
        }
        offer.destroy();
    }
    if let Some(target) = target.upgrade() {
        *target.pending.lock().unwrap() = Some(result);
        (target.wake)();
    }
}

impl State {
    // Never block the clipboard event loop waiting for another client.
    fn receive_uris(
        &self,
        offer: &DragOffer,
    ) -> io::Result<(RegistrationToken, RegistrationToken)> {
        let pipe = offer.receive(MIME.into())?;
        set_non_blocking(pipe.as_raw_fd())?;
        let mut bytes = Vec::new();
        let reader = self
            .loop_handle
            .insert_source(pipe, move |_, file, state| {
                let mut buffer = [0; 8192];
                let result = loop {
                    match (&**file).read(&mut buffer) {
                        Ok(0) => {
                            break String::from_utf8(std::mem::take(&mut bytes))
                                .map_err(|e| Error::new(ErrorKind::InvalidData, e));
                        }
                        Ok(n) if bytes.len() + n <= MAX_BYTES => {
                            bytes.extend_from_slice(&buffer[..n])
                        }
                        Ok(_) => {
                            break Err(Error::new(ErrorKind::InvalidData, "URI list too large"));
                        }
                        Err(e) if e.kind() == ErrorKind::WouldBlock => return PostAction::Continue,
                        Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                        Err(e) => break Err(e),
                    }
                };
                if let Some(t) = state.transfer.take() {
                    state.loop_handle.remove(t.timer);
                    complete(t.offer, &t.target, result);
                }
                PostAction::Remove
            })
            .map_err(Error::other)?;
        let timer = Timer::from_duration(Duration::from_secs(5));
        let timer = self
            .loop_handle
            .insert_source(timer, |_, _, state| {
                if let Some(t) = state.transfer.take() {
                    state.loop_handle.remove(t.reader);
                    complete(t.offer, &t.target, Err(ErrorKind::TimedOut.into()));
                }
                TimeoutAction::Drop
            })
            .map_err(|e| {
                self.loop_handle.remove(reader);
                Error::other(e.to_string())
            })?;
        Ok((reader, timer))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listener() -> (Arc<Target>, Arc<AtomicUsize>) {
        let wakes = Arc::new(AtomicUsize::new(0));
        let count = wakes.clone();
        let target = Arc::new(Target {
            hovering: AtomicUsize::new(0),
            wake: Box::new(move || {
                count.fetch_add(1, Ordering::Relaxed);
            }),
            pending: Mutex::default(),
        });
        (target, wakes)
    }

    #[test]
    fn only_first_entry_and_last_exit_wake_the_window() {
        let (target, wakes) = listener();
        let mut first = Hover::default();
        let mut second = Hover::default();
        first.enter(&target);
        first.enter(&target);
        second.enter(&target);
        assert!(first.leave().is_some());
        assert!(first.leave().is_none());
        assert_eq!(wakes.load(Ordering::Relaxed), 1);
        drop(second);
        assert_eq!(target.hovering.load(Ordering::Acquire), 0);
        assert_eq!(wakes.load(Ordering::Relaxed), 2);
        first.enter(&target);
        first.leave();
        assert_eq!(wakes.load(Ordering::Relaxed), 4);
    }

    #[test]
    fn changing_profiles_invalidates_hover_and_pending_transfer() {
        let old = UriDrops::subscribe(1, || {});
        let mut seat = Hover::default();
        seat.enter(&old.target);
        assert!(old.hovering());
        let transfer = Arc::downgrade(&seat.leave().unwrap());
        seat.enter(&old.target);
        drop(old);
        let next = UriDrops::subscribe(1, || {});
        assert!(seat.leave().is_none());
        assert!(transfer.upgrade().is_none());
        assert!(!next.hovering());
        assert!(next.take().is_none());
    }

    #[test]
    fn dropping_an_old_window_preserves_the_replacement_subscription() {
        let old = UriDrops::subscribe(2, || {});
        let next = UriDrops::subscribe(2, || {});
        drop(old);
        let current = TARGETS.lock().unwrap().get(&2).cloned().unwrap();
        assert!(current.ptr_eq(&Arc::downgrade(&next.target)));
        drop(next);
        assert!(!TARGETS.lock().unwrap().contains_key(&2));
    }
}
