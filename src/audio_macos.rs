//! Low-latency 44,100 Hz streaming audio output across macOS (CoreAudio AudioQueue),
//! Windows (WinMM `waveOut`), and Linux (PulseAudio / PipeWire `libpulse-simple` with ALSA
//! `libasound` fallback), degrading cleanly to silent ring-buffer mode when running headless.

use std::sync::{Arc, Mutex};

const RING_CAPACITY: usize = 16_384;

pub struct AudioRingBuffer {
    buf: Vec<f32>,
    read_idx: usize,
    write_idx: usize,
    count: usize,
}

impl AudioRingBuffer {
    fn new() -> Self {
        Self {
            buf: vec![0.0; RING_CAPACITY],
            read_idx: 0,
            write_idx: 0,
            count: 0,
        }
    }

    pub fn push_slice(&mut self, samples: &[f32]) {
        for &s in samples {
            if self.count == RING_CAPACITY {
                self.read_idx = (self.read_idx + 1) % RING_CAPACITY;
                self.count -= 1;
            }
            self.buf[self.write_idx] = s;
            self.write_idx = (self.write_idx + 1) % RING_CAPACITY;
            self.count += 1;
        }
    }

    #[allow(dead_code)]
    fn pop_into_stereo(&mut self, out_stereo: &mut [f32]) {
        let mut last = 0.0f32;
        for frame in out_stereo.chunks_exact_mut(2) {
            let s = if self.count > 0 {
                let v = self.buf[self.read_idx];
                self.read_idx = (self.read_idx + 1) % RING_CAPACITY;
                self.count -= 1;
                last = v;
                v
            } else {
                last *= 0.95;
                last
            };
            frame[0] = s;
            frame[1] = s;
        }
    }

    pub fn buffered_samples(&self) -> usize {
        self.count
    }
}

pub struct AudioOutput {
    ring: Arc<Mutex<AudioRingBuffer>>,
    #[cfg(target_os = "macos")]
    _backend: Option<macos::CoreAudioHandle>,
    #[cfg(target_os = "windows")]
    _backend: Option<windows::WinMmAudioHandle>,
    #[cfg(target_os = "linux")]
    _backend: Option<linux::LinuxAudioHandle>,
}

impl AudioOutput {
    pub fn new() -> Self {
        let ring = Arc::new(Mutex::new(AudioRingBuffer::new()));
        #[cfg(target_os = "macos")]
        let _backend = macos::start_audio_queue(Arc::clone(&ring));
        #[cfg(target_os = "windows")]
        let _backend = windows::start_waveout(Arc::clone(&ring));
        #[cfg(target_os = "linux")]
        let _backend = linux::start_linux_audio(Arc::clone(&ring));
        Self {
            ring,
            #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
            _backend,
        }
    }

    pub fn push_samples(&self, samples: &[f32]) {
        if let Ok(mut guard) = self.ring.lock() {
            guard.push_slice(samples);
        }
    }

    pub fn buffered_samples(&self) -> usize {
        self.ring.lock().map(|g| g.buffered_samples()).unwrap_or(0)
    }
}

impl Default for AudioOutput {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use super::AudioRingBuffer;
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::{Arc, Mutex};

    const FORMAT_LINEAR_PCM: u32 = 0x6C70_636D;
    const FLAG_IS_FLOAT: u32 = 1 << 0;
    const FLAG_IS_PACKED: u32 = 1 << 3;
    const BUFFER_FRAMES: u32 = 1024;
    const NUM_BUFFERS: usize = 3;

    #[repr(C)]
    struct AudioStreamBasicDescription {
        m_sample_rate: f64,
        m_format_id: u32,
        m_format_flags: u32,
        m_bytes_per_packet: u32,
        m_frames_per_packet: u32,
        m_bytes_per_frame: u32,
        m_channels_per_frame: u32,
        m_bits_per_channel: u32,
        m_reserved: u32,
    }

    #[repr(C)]
    struct AudioQueueBuffer {
        m_audio_data_bytes_capacity: u32,
        m_audio_data: *mut c_void,
        m_audio_data_byte_size: u32,
        m_user_data: *mut c_void,
        m_packet_description_capacity: u32,
        m_packet_descriptions: *mut c_void,
        m_packet_description_count: u32,
    }

    type AudioQueueRef = *mut c_void;
    type AudioQueueBufferRef = *mut AudioQueueBuffer;
    type AudioQueueOutputCallback = Option<
        unsafe extern "C" fn(user_data: *mut c_void, aq: AudioQueueRef, buf: AudioQueueBufferRef),
    >;

    #[link(name = "AudioToolbox", kind = "framework")]
    extern "C" {
        fn AudioQueueNewOutput(
            in_format: *const AudioStreamBasicDescription,
            in_callback_proc: AudioQueueOutputCallback,
            in_user_data: *mut c_void,
            in_callback_run_loop: *mut c_void,
            in_callback_run_loop_mode: *mut c_void,
            in_flags: u32,
            out_aq: *mut AudioQueueRef,
        ) -> i32;
        fn AudioQueueAllocateBuffer(
            in_aq: AudioQueueRef,
            in_buffer_byte_size: u32,
            out_buffer: *mut AudioQueueBufferRef,
        ) -> i32;
        fn AudioQueueEnqueueBuffer(
            in_aq: AudioQueueRef,
            in_buffer: AudioQueueBufferRef,
            in_num_packet_descs: u32,
            in_packet_descs: *const c_void,
        ) -> i32;
        fn AudioQueueStart(in_aq: AudioQueueRef, in_start_time: *const c_void) -> i32;
        fn AudioQueueStop(in_aq: AudioQueueRef, in_immediate: bool) -> i32;
        fn AudioQueueDispose(in_aq: AudioQueueRef, in_immediate: bool) -> i32;
    }

    pub struct CoreAudioHandle {
        queue: AudioQueueRef,
        ring_ptr: *mut Arc<Mutex<AudioRingBuffer>>,
    }

    unsafe impl Send for CoreAudioHandle {}

    impl Drop for CoreAudioHandle {
        fn drop(&mut self) {
            unsafe {
                AudioQueueStop(self.queue, true);
                AudioQueueDispose(self.queue, true);
                drop(Box::from_raw(self.ring_ptr));
            }
        }
    }

    unsafe extern "C" fn aq_callback(
        user_data: *mut c_void,
        queue: AudioQueueRef,
        buffer: AudioQueueBufferRef,
    ) {
        let ring = &*(user_data as *const Arc<Mutex<AudioRingBuffer>>);
        let frames = (*buffer).m_audio_data_byte_size / 8;
        let out_slice = std::slice::from_raw_parts_mut(
            (*buffer).m_audio_data as *mut f32,
            frames as usize * 2,
        );
        if let Ok(mut guard) = ring.lock() {
            guard.pop_into_stereo(out_slice);
        } else {
            out_slice.fill(0.0);
        }
        AudioQueueEnqueueBuffer(queue, buffer, 0, ptr::null());
    }

    pub fn start_audio_queue(ring: Arc<Mutex<AudioRingBuffer>>) -> Option<CoreAudioHandle> {
        let fmt = AudioStreamBasicDescription {
            m_sample_rate: 44_100.0,
            m_format_id: FORMAT_LINEAR_PCM,
            m_format_flags: FLAG_IS_FLOAT | FLAG_IS_PACKED,
            m_bytes_per_packet: 8,
            m_frames_per_packet: 1,
            m_bytes_per_frame: 8,
            m_channels_per_frame: 2,
            m_bits_per_channel: 32,
            m_reserved: 0,
        };

        let ring_ptr = Box::into_raw(Box::new(ring));
        let mut queue: AudioQueueRef = ptr::null_mut();
        let status = unsafe {
            AudioQueueNewOutput(
                &fmt,
                Some(aq_callback),
                ring_ptr as *mut c_void,
                ptr::null_mut(),
                ptr::null_mut(),
                0,
                &mut queue,
            )
        };
        if status != 0 || queue.is_null() {
            unsafe { drop(Box::from_raw(ring_ptr)) };
            return None;
        }

        let buf_bytes = BUFFER_FRAMES * fmt.m_bytes_per_frame;
        for _ in 0..NUM_BUFFERS {
            let mut buf: AudioQueueBufferRef = ptr::null_mut();
            let alloc_res = unsafe { AudioQueueAllocateBuffer(queue, buf_bytes, &mut buf) };
            if alloc_res != 0 || buf.is_null() {
                unsafe {
                    AudioQueueDispose(queue, true);
                    drop(Box::from_raw(ring_ptr));
                }
                return None;
            }
            unsafe {
                (*buf).m_audio_data_byte_size = buf_bytes;
                ptr::write_bytes((*buf).m_audio_data as *mut u8, 0, buf_bytes as usize);
                AudioQueueEnqueueBuffer(queue, buf, 0, ptr::null());
            }
        }

        let start_res = unsafe { AudioQueueStart(queue, ptr::null()) };
        if start_res != 0 {
            unsafe {
                AudioQueueDispose(queue, true);
                drop(Box::from_raw(ring_ptr));
            }
            return None;
        }

        Some(CoreAudioHandle { queue, ring_ptr })
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use super::AudioRingBuffer;
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread::{self, JoinHandle};
    use std::time::Duration;

    const WAVE_MAPPER: u32 = 0xFFFF_FFFF;
    const WAVE_FORMAT_PCM: u16 = 1;
    const WHDR_DONE: u32 = 0x0000_0001;
    const BUFFER_FRAMES: usize = 735; // ~16.6ms at 44.1 kHz
    const NUM_BUFFERS: usize = 4;

    type HWaveOut = *mut c_void;

    #[repr(C, packed)]
    struct WaveFormatEx {
        w_format_tag: u16,
        n_channels: u16,
        n_samples_per_sec: u32,
        n_avg_bytes_per_sec: u32,
        n_block_align: u16,
        w_bits_per_sample: u16,
        cb_size: u16,
    }

    #[repr(C, packed)]
    struct WaveHdr {
        lp_data: *mut u8,
        dw_buffer_length: u32,
        dw_bytes_recorded: u32,
        dw_user: usize,
        dw_flags: u32,
        dw_loops: u32,
        lp_next: *mut WaveHdr,
        reserved: usize,
    }

    #[link(name = "winmm")]
    extern "system" {
        fn waveOutOpen(
            phwo: *mut HWaveOut,
            u_device_id: u32,
            pwfx: *const WaveFormatEx,
            dw_callback: usize,
            dw_instance: usize,
            fdw_open: u32,
        ) -> u32;
        fn waveOutPrepareHeader(hwo: HWaveOut, pwh: *mut WaveHdr, cbwh: u32) -> u32;
        fn waveOutUnprepareHeader(hwo: HWaveOut, pwh: *mut WaveHdr, cbwh: u32) -> u32;
        fn waveOutWrite(hwo: HWaveOut, pwh: *mut WaveHdr, cbwh: u32) -> u32;
        fn waveOutReset(hwo: HWaveOut) -> u32;
        fn waveOutClose(hwo: HWaveOut) -> u32;
    }

    pub struct WinMmAudioHandle {
        stop: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
    }

    impl Drop for WinMmAudioHandle {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(jh) = self.thread.take() {
                let _ = jh.join();
            }
        }
    }

    pub fn start_waveout(ring: Arc<Mutex<AudioRingBuffer>>) -> Option<WinMmAudioHandle> {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);

        let thread = thread::Builder::new()
            .name("arcade-winmm-audio".to_string())
            .spawn(move || unsafe {
                let fmt = WaveFormatEx {
                    w_format_tag: WAVE_FORMAT_PCM,
                    n_channels: 2,
                    n_samples_per_sec: 44_100,
                    n_avg_bytes_per_sec: 44_100 * 4,
                    n_block_align: 4,
                    w_bits_per_sample: 16,
                    cb_size: 0,
                };
                let mut hwo: HWaveOut = ptr::null_mut();
                if waveOutOpen(&mut hwo, WAVE_MAPPER, &fmt, 0, 0, 0) != 0 || hwo.is_null() {
                    return;
                }

                let hdr_size = std::mem::size_of::<WaveHdr>() as u32;
                let samples_per_buf = BUFFER_FRAMES * 2;
                let bytes_per_buf = (samples_per_buf * std::mem::size_of::<i16>()) as u32;

                let mut pcm_bufs: Vec<Box<[i16]>> = (0..NUM_BUFFERS)
                    .map(|_| vec![0i16; samples_per_buf].into_boxed_slice())
                    .collect();
                let mut hdrs: Vec<Box<WaveHdr>> = pcm_bufs
                    .iter_mut()
                    .map(|b| {
                        Box::new(WaveHdr {
                            lp_data: b.as_mut_ptr().cast(),
                            dw_buffer_length: bytes_per_buf,
                            dw_bytes_recorded: 0,
                            dw_user: 0,
                            dw_flags: 0,
                            dw_loops: 0,
                            lp_next: ptr::null_mut(),
                            reserved: 0,
                        })
                    })
                    .collect();
                let mut prepared = [false; NUM_BUFFERS];
                let mut queued = [false; NUM_BUFFERS];

                for i in 0..NUM_BUFFERS {
                    if waveOutPrepareHeader(hwo, &mut *hdrs[i], hdr_size) == 0 {
                        prepared[i] = true;
                    }
                }

                let mut float_scratch = vec![0.0f32; samples_per_buf];
                while !stop_bg.load(Ordering::Relaxed) {
                    let mut wrote_any = false;
                    for i in 0..NUM_BUFFERS {
                        if !prepared[i] {
                            continue;
                        }
                        let flags = { hdrs[i].dw_flags };
                        if !queued[i] || (flags & WHDR_DONE) != 0 {
                            if let Ok(mut guard) = ring.lock() {
                                guard.pop_into_stereo(&mut float_scratch);
                            } else {
                                float_scratch.fill(0.0);
                            }
                            for (dst, &src) in pcm_bufs[i].iter_mut().zip(float_scratch.iter()) {
                                *dst = (src.clamp(-1.0, 1.0) * 32767.0) as i16;
                            }
                            hdrs[i].dw_flags = flags & !WHDR_DONE;
                            if waveOutWrite(hwo, &mut *hdrs[i], hdr_size) == 0 {
                                queued[i] = true;
                                wrote_any = true;
                            }
                        }
                    }
                    if !wrote_any {
                        thread::sleep(Duration::from_millis(3));
                    }
                }

                waveOutReset(hwo);
                for i in 0..NUM_BUFFERS {
                    if prepared[i] {
                        waveOutUnprepareHeader(hwo, &mut *hdrs[i], hdr_size);
                    }
                }
                waveOutClose(hwo);
            })
            .ok()?;

        Some(WinMmAudioHandle {
            stop,
            thread: Some(thread),
        })
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::AudioRingBuffer;
    use std::ffi::{c_char, c_void};
    use std::ptr;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread::{self, JoinHandle};

    const RTLD_LAZY: i32 = 1;
    const BUFFER_FRAMES: usize = 512;

    #[link(name = "dl")]
    extern "C" {
        fn dlopen(filename: *const c_char, flags: i32) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        fn dlclose(handle: *mut c_void) -> i32;
    }

    #[repr(C)]
    struct PaSampleSpec {
        format: i32,
        rate: u32,
        channels: u8,
    }

    #[repr(C)]
    struct PaBufferAttr {
        maxlength: u32,
        tlength: u32,
        prebuf: u32,
        minreq: u32,
        fragsize: u32,
    }

    pub struct LinuxAudioHandle {
        stop: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
    }

    impl Drop for LinuxAudioHandle {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(jh) = self.thread.take() {
                let _ = jh.join();
            }
        }
    }

    unsafe fn run_pulse_simple(ring: &Arc<Mutex<AudioRingBuffer>>, stop: &AtomicBool) -> bool {
        let lib = dlopen(b"libpulse-simple.so.0\0".as_ptr().cast(), RTLD_LAZY);
        if lib.is_null() {
            return false;
        }
        let p_new = dlsym(lib, b"pa_simple_new\0".as_ptr().cast());
        let p_write = dlsym(lib, b"pa_simple_write\0".as_ptr().cast());
        let p_free = dlsym(lib, b"pa_simple_free\0".as_ptr().cast());
        if p_new.is_null() || p_write.is_null() || p_free.is_null() {
            dlclose(lib);
            return false;
        }

        type PaNewFn = unsafe extern "C" fn(
            *const c_char,
            *const c_char,
            i32,
            *const c_char,
            *const c_char,
            *const PaSampleSpec,
            *const c_void,
            *const PaBufferAttr,
            *mut i32,
        ) -> *mut c_void;
        type PaWriteFn = unsafe extern "C" fn(*mut c_void, *const c_void, usize, *mut i32) -> i32;
        type PaFreeFn = unsafe extern "C" fn(*mut c_void);

        let pa_new: PaNewFn = std::mem::transmute(p_new);
        let pa_write: PaWriteFn = std::mem::transmute(p_write);
        let pa_free: PaFreeFn = std::mem::transmute(p_free);

        // PA_STREAM_PLAYBACK = 1, PA_SAMPLE_FLOAT32LE = 5
        let spec = PaSampleSpec {
            format: 5,
            rate: 44_100,
            channels: 2,
        };
        let attr = PaBufferAttr {
            maxlength: u32::MAX,
            tlength: (BUFFER_FRAMES * 2 * 4 * 3) as u32,
            prebuf: u32::MAX,
            minreq: u32::MAX,
            fragsize: u32::MAX,
        };
        let mut err = 0i32;
        let pa = pa_new(
            ptr::null(),
            b"RustArcade\0".as_ptr().cast(),
            1,
            ptr::null(),
            b"Arcade Audio\0".as_ptr().cast(),
            &spec,
            ptr::null(),
            &attr,
            &mut err,
        );
        if pa.is_null() {
            dlclose(lib);
            return false;
        }

        let mut stereo_buf = vec![0.0f32; BUFFER_FRAMES * 2];
        let byte_len = stereo_buf.len() * std::mem::size_of::<f32>();
        while !stop.load(Ordering::Relaxed) {
            if let Ok(mut guard) = ring.lock() {
                guard.pop_into_stereo(&mut stereo_buf);
            } else {
                stereo_buf.fill(0.0);
            }
            if pa_write(pa, stereo_buf.as_ptr().cast(), byte_len, &mut err) < 0 {
                break;
            }
        }

        pa_free(pa);
        dlclose(lib);
        true
    }

    unsafe fn run_alsa(ring: &Arc<Mutex<AudioRingBuffer>>, stop: &AtomicBool) -> bool {
        let lib = dlopen(b"libasound.so.2\0".as_ptr().cast(), RTLD_LAZY);
        if lib.is_null() {
            return false;
        }
        let p_open = dlsym(lib, b"snd_pcm_open\0".as_ptr().cast());
        let p_set_params = dlsym(lib, b"snd_pcm_set_params\0".as_ptr().cast());
        let p_writei = dlsym(lib, b"snd_pcm_writei\0".as_ptr().cast());
        let p_recover = dlsym(lib, b"snd_pcm_recover\0".as_ptr().cast());
        let p_close = dlsym(lib, b"snd_pcm_close\0".as_ptr().cast());
        if p_open.is_null()
            || p_set_params.is_null()
            || p_writei.is_null()
            || p_recover.is_null()
            || p_close.is_null()
        {
            dlclose(lib);
            return false;
        }

        type SndOpenFn =
            unsafe extern "C" fn(*mut *mut c_void, *const c_char, i32, i32) -> i32;
        type SndSetParamsFn =
            unsafe extern "C" fn(*mut c_void, i32, i32, u32, u32, i32, u32) -> i32;
        type SndWriteiFn = unsafe extern "C" fn(*mut c_void, *const c_void, usize) -> isize;
        type SndRecoverFn = unsafe extern "C" fn(*mut c_void, i32, i32) -> i32;
        type SndCloseFn = unsafe extern "C" fn(*mut c_void) -> i32;

        let snd_open: SndOpenFn = std::mem::transmute(p_open);
        let snd_set_params: SndSetParamsFn = std::mem::transmute(p_set_params);
        let snd_writei: SndWriteiFn = std::mem::transmute(p_writei);
        let snd_recover: SndRecoverFn = std::mem::transmute(p_recover);
        let snd_close: SndCloseFn = std::mem::transmute(p_close);

        let mut pcm: *mut c_void = ptr::null_mut();
        // SND_PCM_STREAM_PLAYBACK = 0
        if snd_open(&mut pcm, b"default\0".as_ptr().cast(), 0, 0) < 0 || pcm.is_null() {
            dlclose(lib);
            return false;
        }
        // SND_PCM_FORMAT_S16_LE = 2, SND_PCM_ACCESS_RW_INTERLEAVED = 3
        if snd_set_params(pcm, 2, 3, 2, 44_100, 1, 35_000) < 0 {
            snd_close(pcm);
            dlclose(lib);
            return false;
        }

        let mut float_buf = vec![0.0f32; BUFFER_FRAMES * 2];
        let mut i16_buf = vec![0i16; BUFFER_FRAMES * 2];
        while !stop.load(Ordering::Relaxed) {
            if let Ok(mut guard) = ring.lock() {
                guard.pop_into_stereo(&mut float_buf);
            } else {
                float_buf.fill(0.0);
            }
            for (dst, &src) in i16_buf.iter_mut().zip(float_buf.iter()) {
                *dst = (src.clamp(-1.0, 1.0) * 32767.0) as i16;
            }
            let written = snd_writei(pcm, i16_buf.as_ptr().cast(), BUFFER_FRAMES);
            if written < 0 && snd_recover(pcm, written as i32, 1) < 0 {
                break;
            }
        }

        snd_close(pcm);
        dlclose(lib);
        true
    }

    pub fn start_linux_audio(ring: Arc<Mutex<AudioRingBuffer>>) -> Option<LinuxAudioHandle> {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);

        let thread = thread::Builder::new()
            .name("arcade-linux-audio".to_string())
            .spawn(move || unsafe {
                if !run_pulse_simple(&ring, &stop_bg) {
                    let _ = run_alsa(&ring, &stop_bg);
                }
            })
            .ok()?;

        Some(LinuxAudioHandle {
            stop,
            thread: Some(thread),
        })
    }
}
