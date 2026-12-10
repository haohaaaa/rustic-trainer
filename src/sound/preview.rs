use std::time::{Duration, Instant};

use crate::abi::{Api, Field, Method, Object, RetainedObject};

use super::transport::{EventTransport, enable_position_tracking, voice};

pub(super) const CONTAINER: &std::ffi::CStr = c"soundlib.SoundContainer";
pub(super) const TRIGGER: &std::ffi::CStr = c"soundlib.SoundTriggerInfo";
const PLAYING: &std::ffi::CStr =
    c"System.Collections.Generic.Dictionary`2<System.UInt32,System.Boolean>";
const REQUEST_SETTLE: Duration = Duration::from_millis(500);

pub(super) fn valid_id(id: u32) -> bool {
    id != 0 && id != u32::MAX
}

pub(super) struct PreviewTargets {
    source: Method,
    loaded: Field,
    play: Method,
    playing: Method,
    has_request: Method,
    stop: Method,
}

impl PreviewTargets {
    pub fn resolve(api: Api) -> Option<Self> {
        Some(Self {
            source: api
                .method(c"via.Component", c"get_GameObject", c"via.GameObject", 0)
                .ok()?,
            loaded: api.field(CONTAINER, c"_LoadedData", c"System.Boolean")?,
            play: api
                .method(
                    CONTAINER,
                    c"trigger(soundlib.SoundTriggerInfo)",
                    c"System.UInt32",
                    1,
                )
                .ok()?,
            playing: api
                .method(CONTAINER, c"get_PlayingRequestIdDict", PLAYING, 0)
                .ok()?,
            has_request: api
                .method(PLAYING, c"ContainsKey", c"System.Boolean", 1)
                .ok()?,
            stop: api
                .static_method(
                    c"soundlib.SoundManager",
                    c"stopEventByRequestId",
                    c"System.Void",
                    3,
                )
                .ok()?,
        })
    }

    pub fn start(
        &self,
        api: Api,
        container: Object,
        info: Object,
        now: Instant,
    ) -> Result<EventPreview, &'static str> {
        let unavailable = "The sound source is unavailable.";
        if api.bool_field(self.loaded, container) != Some(true) {
            return Err(unavailable);
        }
        let source = api
            .object(self.source, container)
            .and_then(|go| api.retain(go))
            .ok_or(unavailable)?;
        let owner = api.retain(container).ok_or(unavailable)?;
        let request = enable_position_tracking(api, container, info, || {
            api.u32_with_object(self.play, container, info)
        })
        .filter(|&id| valid_id(id))
        .ok_or("The game did not return a sound request ID.")?;
        log::trace!("Sound preview requested: {request}");
        Ok(EventPreview {
            owner,
            source,
            request,
            started: now,
            paused: false,
        })
    }

    pub fn ended(&self, api: Api, preview: &EventPreview, now: Instant) -> bool {
        let container = preview.owner.get();
        api.bool_field(self.loaded, container) == Some(false)
            || (now.saturating_duration_since(preview.started) >= REQUEST_SETTLE
                && api.object(self.playing, container).and_then(|dict| {
                    api.boolean_with_i32(self.has_request, dict, preview.request as i32)
                }) == Some(false))
    }

    pub fn stop(&self, api: Api, preview: &EventPreview) -> bool {
        api.bool_field(self.loaded, preview.owner.get()) == Some(false)
            || api
                .call_static_object_u32_u32(self.stop, preview.source.get(), preview.request, 100)
                .is_some()
    }
}

pub(super) struct EventPreview {
    owner: RetainedObject,
    source: RetainedObject,
    request: u32,
    started: Instant,
    paused: bool,
}

impl EventPreview {
    pub fn container_addr(&self) -> usize {
        self.owner.get().addr()
    }

    pub fn transport(&self, api: Api) -> EventTransport {
        voice(api, self.owner.get(), self.request).map_or_else(EventTransport::default, |voice| {
            voice.transport(self.paused)
        })
    }

    pub fn set_paused(
        &mut self,
        api: Api,
        playing_id: u32,
        paused: bool,
    ) -> Result<(), &'static str> {
        let voice = voice(api, self.owner.get(), self.request)
            .filter(|voice| voice.id == playing_id)
            .ok_or("This playback instance has ended.")?;
        if self.paused != paused {
            voice.set_paused(paused);
            self.paused = paused;
        }
        Ok(())
    }

    pub fn seek(&self, api: Api, playing_id: u32, milliseconds: u32) -> Result<(), &'static str> {
        let voice = voice(api, self.owner.get(), self.request)
            .filter(|voice| voice.id == playing_id)
            .ok_or("This playback instance has ended.")?;
        voice.seek(milliseconds)
    }
}
