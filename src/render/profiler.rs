//! Measures how long each render pass takes on the GPU, using GL_TIME_ELAPSED queries
//! (macOS doesn't fill in GL_TIMESTAMP ones). One query runs from each mark to the next.
//! The GPU runs behind the CPU, so results are read a few frames later to avoid waiting for it.
use std::time::Instant;

use ogl33::*;

const FRAMES_IN_FLIGHT: usize = 4;

#[derive(Default)]
struct FrameQueries {
    queries: Vec<GLuint>,
    names: Vec<&'static str>,
    used: usize,
}

pub(crate) struct GpuProfiler {
    frames: Vec<FrameQueries>,
    current: usize,
    totals: Vec<(&'static str, f64)>,
    samples: u32,
    last_print: Instant,
    last_frame: Instant,
    frame_ms: f64,
    frame_count: u32,
    cpu_mark: Instant,
    cpu: Vec<(&'static str, f64)>,
}

impl GpuProfiler {
    pub fn new() -> Self {
        Self {
            frames: (0..FRAMES_IN_FLIGHT).map(|_| FrameQueries::default()).collect(),
            current: 0,
            totals: Vec::new(),
            samples: 0,
            last_print: Instant::now(),
            last_frame: Instant::now(),
            frame_ms: 0.0,
            frame_count: 0,
            cpu_mark: Instant::now(),
            cpu: Vec::new(),
        }
    }

    /// Call once at the start of a frame. Collects the oldest frame's results.
    pub fn begin_frame(&mut self) {
        self.frame_ms += self.last_frame.elapsed().as_secs_f64() * 1000.0;
        self.frame_count += 1;
        self.last_frame = Instant::now();
        self.current = (self.current + 1) % FRAMES_IN_FLIGHT;
        let frame = &mut self.frames[self.current];
        //names[i] is the pass query i measured
        if frame.used >= 1 && frame.names.len() >= frame.used {
            let mut available = 0;
            unsafe { glGetQueryObjectiv(frame.queries[frame.used - 1], GL_QUERY_RESULT_AVAILABLE, &mut available); }
            if available != 0 {
                for i in 0..frame.used {
                    let mut nanoseconds = 0u64;
                    unsafe { glGetQueryObjectui64v(frame.queries[i], GL_QUERY_RESULT, &mut nanoseconds); }
                    let ms = nanoseconds as f64 / 1.0e6;
                    let name = frame.names[i];
                    match self.totals.iter_mut().find(|(n, _)| *n == name) {
                        Some((_, total)) => *total += ms,
                        None => self.totals.push((name, ms)),
                    }
                }
                self.samples += 1;
            }
        }
        frame.used = 0;
        frame.names.clear();
        self.begin_query();
        self.cpu_mark = Instant::now();
    }

    /// CPU time spent on something outside the passes (the game's update, the swap).
    pub fn cpu(&mut self, name: &'static str, ms: f64) {
        match self.cpu.iter_mut().find(|(n, _)| *n == name) {
            Some((_, total)) => *total += ms,
            None => self.cpu.push((name, ms)),
        }
    }

    fn begin_query(&mut self) {
        let frame = &mut self.frames[self.current];
        if frame.used == frame.queries.len() {
            let mut query = 0;
            unsafe { glGenQueries(1, &mut query); }
            frame.queries.push(query);
        }
        unsafe { glBeginQuery(GL_TIME_ELAPSED, frame.queries[frame.used]); }
        frame.used += 1;
    }

    /// Marks the end of the pass called `name` (the GPU time since the previous mark).
    pub fn mark(&mut self, name: &'static str) {
        unsafe { glEndQuery(GL_TIME_ELAPSED); }
        self.frames[self.current].names.push(name);
        self.begin_query();
        let ms = self.cpu_mark.elapsed().as_secs_f64() * 1000.0;
        self.cpu(name, ms);
        self.cpu_mark = Instant::now();
    }

    /// Closes the frame's last query (call after the last mark).
    pub fn end_frame(&mut self) {
        unsafe { glEndQuery(GL_TIME_ELAPSED); }
        let frame = &mut self.frames[self.current];
        frame.used -= 1; //that last query measured nothing worth keeping
    }

    /// Prints the average time per pass about once a second.
    pub fn report(&mut self) {
        if self.last_print.elapsed().as_secs_f32() < 1.0 || self.samples == 0 {
            return;
        }
        let n = self.samples as f64;
        let total: f64 = self.totals.iter().map(|(_, ms)| ms).sum::<f64>() / n;
        let parts: Vec<String> = self.totals.iter()
            .filter(|(_, ms)| ms / n >= 0.01)
            .map(|(name, ms)| format!("{name} {:.2}", ms / n))
            .collect();
        let frame = self.frame_ms / self.frame_count.max(1) as f64;
        println!("frame {frame:.2} ms ({:.0} fps) | GPU {total:.2} ms | {}", 1000.0 / frame, parts.join(" | "));
        let frames = self.frame_count.max(1) as f64;
        let cpu: Vec<String> = self.cpu.iter().filter(|(_, ms)| ms / frames >= 0.05).map(|(name, ms)| format!("{name} {:.2}", ms / frames)).collect();
        //(measuring the GPU makes the CPU wait for it at times, so frames are slower while it's on)
        println!("  CPU {:.2} ms | {}", self.cpu.iter().map(|(_, ms)| ms).sum::<f64>() / frames, cpu.join(" | "));
        self.cpu.clear();
        self.totals.clear();
        self.samples = 0;
        self.frame_ms = 0.0;
        self.frame_count = 0;
        self.last_print = Instant::now();
    }
}

impl Drop for GpuProfiler {
    fn drop(&mut self) {
        for frame in &self.frames {
            unsafe { glDeleteQueries(frame.queries.len() as GLsizei, frame.queries.as_ptr()); }
        }
    }
}

/// Marks the end of a pass if the profiler is on.
pub(crate) fn mark(profiler: &mut Option<GpuProfiler>, name: &'static str) {
    if let Some(profiler) = profiler {
        profiler.mark(name);
    }
}
