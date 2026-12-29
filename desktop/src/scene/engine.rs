//! The scene's own thread and graphics device. GPUI has no shaders of the app's and no way to take a texture from another
//! device, so the light is traced here and finished pictures are handed over.
//!
//! Two pictures, because they change at two speeds:
//!
//! - **the table** (deck, sleeve, letters, shadows), which only the slow light and the needle change: traced a few rows at
//!   a time under each frame of the record, handed over when it is clean, every few seconds. After a jump (another song,
//!   a seek, another size) it is traced at once and handed over as soon as it can be looked at, then cleaned.
//! - **the record**, a small box traced for every frame while it turns.
//!
//! The thread draws a record only after the window has taken the one before: a window that is hidden stops it, and so does
//! a pause, once both pictures are clean. No timer runs then. When the frames get heavy it first traces fewer rows, then
//! halves the frames of the record.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use psytify_core::player::level::levels;

use super::table::{Board, NUMBERS, Table};
use super::{Drawn, Picture, Set};

/// Samples a pixel gets in one pass of the table, and how many passes: to be looked at, to be clean, to rest on.
const SAMPLES: f32 = 2.0;
const FIRST: u32 = 14;
const CLEAN: u32 = 26;
const STILL: u32 = 72;
/// Pixels of the table traced under one frame of the record.
const ROWS_OF: f32 = 130_000.0;
/// The record: samples of the grooves and of the label for a frame, how many frames the grooves average, and how many a
/// record at rest.
const GROOVES: f32 = 2.0;
const TURNING: f32 = 5.0;
const AVERAGE: f32 = 8.0;
const REST: u32 = 24;
/// A frame of the record, and the one of a computer that cannot keep up.
const FRAME: Duration = Duration::from_micros(16_667);
const SLOW_FRAME: Duration = Duration::from_micros(33_333);
/// A frame that costs more than this is heavy; under the second there is room for more.
const HEAVY: f32 = 9.0;
const LIGHT: f32 = 5.0;
/// 33 turns and a third a minute, in radians a second, and how long the record takes to reach its speed or to stop.
const TURN: f32 = 100.0 / 3.0 / 60.0 * std::f32::consts::TAU;
const SPIN_UP: f32 = 0.35;
/// How fast the light on the grooves follows the bass: quick to open, slow to close (seconds).
const BEAT: (f32, f32) = (0.04, 0.22);
/// The song has jumped when it moves by more than this between two looks.
const JUMP: f32 = 0.015;

/// What the window wants to see.
#[derive(Clone)]
struct Want {
    set: Arc<Set>,
    table: Table,
    playing: bool,
    /// Reduced motion: the record does not turn and its light does not follow the music.
    still: bool,
}

#[derive(Default)]
struct Desk {
    want: Option<Want>,
    /// The wanted has changed since the thread looked.
    fresh: bool,
    drawn: Drawn,
}

struct Shared {
    desk: Mutex<Desk>,
    change: Condvar,
    stop: AtomicBool,
    failed: AtomicBool,
}

impl Shared {
    fn desk(&self) -> MutexGuard<'_, Desk> {
        self.desk.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Says that the scene is over however the thread ends.
struct Ending<'a>(&'a Shared, &'a dyn Fn());

impl Drop for Ending<'_> {
    fn drop(&mut self) {
        if !self.0.stop.load(Ordering::Relaxed) {
            self.0.failed.store(true, Ordering::Relaxed);
            (self.1)();
        }
    }
}

pub struct Engine {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Engine {
    /// Starts the thread; `wake` is called when there is something to take.
    pub fn start(wake: impl Fn() + Send + 'static) -> Option<Self> {
        let shared = Arc::new(Shared {
            desk: Mutex::default(),
            change: Condvar::new(),
            stop: AtomicBool::new(false),
            failed: AtomicBool::new(false),
        });
        let theirs = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name("psytify-scene".to_owned())
            .spawn(move || {
                let _ending = Ending(&theirs, &wake);
                run(&theirs, &wake);
            })
            .ok()?;
        Some(Self { shared, thread: Some(thread) })
    }

    pub fn want(&self, set: &Arc<Set>, table: Table, playing: bool, still: bool) {
        let mut desk = self.shared.desk();
        let same = desk.want.as_ref().is_some_and(|want| {
            Arc::ptr_eq(&want.set, set)
                && want.playing == playing
                && want.still == still
                && Table { progress: 0.0, ..want.table } == Table { progress: 0.0, ..table }
                && (playing || want.table.progress == table.progress)
        });
        desk.want = Some(Want { set: Arc::clone(set), table, playing, still });
        if !same {
            desk.fresh = true;
            drop(desk);
            self.shared.change.notify_all();
        }
    }

    /// The newest pictures, if there are any.
    pub fn take(&self) -> Drawn {
        let drawn = std::mem::take(&mut self.shared.desk().drawn);
        if drawn.record.is_some() {
            self.shared.change.notify_all();
        }
        drawn
    }

    pub fn failed(&self) -> bool {
        self.shared.failed.load(Ordering::Relaxed)
    }
}

impl Drop for Engine {
    /// The device goes with its thread, which is waited for: at most the pass it is tracing.
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        self.shared.change.notify_all();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// A table being traced.
struct Job {
    table: Table,
    /// Passes finished, and the first row of the one going on.
    passes: u32,
    row: u32,
    goal: u32,
}

impl Job {
    fn new(table: Table, goal: u32) -> Self {
        Self { table, passes: 0, row: 0, goal }
    }

    fn done(&self) -> bool {
        self.passes >= self.goal
    }
}

/// How much of the work a frame can take.
struct Pace {
    /// The part of [`ROWS_OF`] traced under a frame.
    rows: f32,
    frame: Duration,
    cost: f32,
}

impl Pace {
    /// A frame has cost `ms`: the next ones do less, or more.
    fn felt(&mut self, ms: f32) {
        self.cost += (ms - self.cost) * 0.08;
        if self.cost > HEAVY {
            self.rows = (self.rows * 0.97).max(0.25);
            if self.rows <= 0.25 && self.cost > HEAVY * 1.6 {
                self.frame = SLOW_FRAME;
            }
        } else if self.cost < LIGHT {
            self.rows = (self.rows * 1.02).min(1.0);
        }
    }
}

fn run(shared: &Shared, wake: &dyn Fn()) -> Option<()> {
    let gpu = Gpu::open()?;
    let mut set: Option<(Arc<Set>, Bound)> = None;
    let mut targets: Option<Targets> = None;
    let mut job: Option<Job> = None;
    let mut pace = Pace { rows: 1.0, frame: FRAME, cost: LIGHT };
    // The record: its angle, its speed, the bass, and the frames averaged so far.
    let (mut angle, mut speed, mut bass, mut averaged) = (0.0_f32, 0.0_f32, 0.0_f32, 0_u32);
    let mut seen_progress = 0.0;
    let mut last = Instant::now();
    loop {
        // Nothing to do: sleep until something changes. No timer, no cost.
        let (want, fresh) = {
            let mut desk = shared.desk();
            loop {
                if shared.stop.load(Ordering::Relaxed) {
                    return Some(());
                }
                if let Some(want) = &desk.want {
                    let turning = want.playing && !want.still;
                    let unfinished = job.as_ref().is_none_or(|job| !job.done()) || averaged < REST;
                    // One record waits to be taken: the window is hidden, or busy.
                    let waiting = desk.drawn.record.is_some() && job.is_some();
                    if desk.fresh || (!waiting && (turning || unfinished)) {
                        break;
                    }
                }
                desk = shared.change.wait(desk).unwrap_or_else(PoisonError::into_inner);
            }
            let fresh = std::mem::take(&mut desk.fresh);
            (desk.want.clone()?, fresh)
        };
        let began = Instant::now();
        let since = began.saturating_duration_since(last).as_secs_f32().min(0.05);
        last = began;

        // What is on the table, and how large the picture is.
        let mut jumped = job.is_none();
        if set.as_ref().is_none_or(|(have, _)| !Arc::ptr_eq(have, &want.set)) {
            jumped |= set.as_ref().is_none_or(|(have, _)| {
                have.song != want.set.song || !Arc::ptr_eq(&have.cover, &want.set.cover)
            });
            let bound = gpu.bind(&want.set, set.take());
            set = Some((Arc::clone(&want.set), bound));
            averaged = 0;
        }
        let (_, bound) = set.as_ref()?;
        let table = Table { letters: bound.letters, ..want.table };
        if targets
            .as_ref()
            .is_none_or(|have| have.size != table.view.size || have.record != table.view.record_box())
        {
            targets = Some(gpu.targets(&table));
            jumped = true;
        }
        let targets = targets.as_ref()?;
        if let Some(job) = &job {
            jumped |= (table.view, table.paint, table.letters)
                != (job.table.view, job.table.paint, job.table.letters);
            jumped |= (table.progress - seen_progress).abs() > JUMP;
        }
        seen_progress = table.progress;
        let turning = want.playing && !want.still;
        if fresh || jumped {
            averaged = 0;
        }

        // A jump: the whole table at once, until it can be looked at.
        let mut handed = None;
        if jumped {
            let mut now = Job::new(table, if turning { CLEAN } else { STILL });
            while now.passes < FIRST {
                gpu.trace_table(targets, bound, &now);
                now.passes += 1;
                if shared.stop.load(Ordering::Relaxed) {
                    return Some(());
                }
            }
            handed = Some(gpu.read_table(targets)?);
            job = Some(now);
        }
        let now = job.get_or_insert_with(|| Job::new(table, STILL));
        if now.done() && (turning || (now.table.progress - table.progress).abs() > JUMP / 4.0) {
            // The light has moved on: another table, unseen until it is clean.
            *now = Job::new(table, if turning { CLEAN } else { STILL });
        }
        now.goal = if turning { now.goal } else { STILL };

        // The record: how far it has turned, and how the light on it follows the bass.
        let toward = if turning { 1.0 } else { 0.0 };
        speed += (toward - speed) * (1.0 - (-since / SPIN_UP).exp());
        if !turning && speed < 0.02 {
            speed = 0.0;
        }
        angle = (angle + since * TURN * speed) % std::f32::consts::TAU;
        let heard = if turning { levels().map_or(0.0, |[low, _, _]| low) } else { 0.0 };
        bass += (heard - bass) * (1.0 - (-since / if heard > bass { BEAT.0 } else { BEAT.1 }).exp());
        let moving = turning || speed > 0.0;
        let weight = 1.0 / (averaged as f32 + 1.0).min(if moving { AVERAGE } else { REST as f32 });
        let rows = (!now.done() && handed.is_none()).then(|| {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let many = (ROWS_OF * pace.rows) as u32 / table.view.size.0.max(1);
            many.max(4)
        });
        let record = gpu.trace_frame(
            targets,
            bound,
            &Frame { table, angle, bass, count: averaged, weight, label: if moving { 1.0 } else { weight } },
            rows.map(|rows| (&*now, rows)),
        )?;
        averaged = if moving { averaged.saturating_add(1).min(1 << 12) } else { averaged + 1 };
        if let Some(rows) = rows {
            now.row += rows;
            if now.row >= table.view.size.1 {
                now.row = 0;
                now.passes += 1;
            }
            // The first table after a jump is handed over again once it is clean.
            if now.done() {
                handed = Some(gpu.read_table(targets)?);
            }
        }
        {
            let mut desk = shared.desk();
            if let Some(table) = handed {
                desk.drawn.table = Some(table);
            }
            // At rest only the finished record is shown.
            if moving || averaged >= REST || desk.drawn.table.is_some() {
                desk.drawn.record = Some((record, targets.record));
            }
        }
        wake();
        pace.felt(began.elapsed().as_secs_f32() * 1000.0);
        if let Some(rest) = pace.frame.checked_sub(began.elapsed()) {
            std::thread::sleep(rest);
        }
    }
}

/// One frame of the record.
struct Frame {
    table: Table,
    angle: f32,
    bass: f32,
    count: u32,
    /// The weight of this frame in the average of the grooves, and in that of the label.
    weight: f32,
    label: f32,
}

/// The song's things on the graphics card.
struct Bound {
    letters: Board,
    words: wgpu::TextureView,
    cover: wgpu::TextureView,
    mark: wgpu::TextureView,
    /// For the table, the grooves and the label: each has its own numbers.
    numbers: [wgpu::Buffer; 3],
    groups: [wgpu::BindGroup; 3],
}

struct Targets {
    size: (u32, u32),
    record: [u32; 4],
    table: wgpu::TextureView,
    grooves: wgpu::TextureView,
    label: wgpu::TextureView,
    table_out: Reader,
    record_out: Reader,
    develop_table: wgpu::BindGroup,
    develop_record: wgpu::BindGroup,
}

/// A finished picture on its way back to the window.
struct Reader {
    size: (u32, u32),
    stride: u32,
    picture: wgpu::Texture,
    view: wgpu::TextureView,
    buffer: wgpu::Buffer,
}

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    table: wgpu::RenderPipeline,
    grooves: wgpu::RenderPipeline,
    turning: wgpu::RenderPipeline,
    develop_table: wgpu::RenderPipeline,
    develop_record: wgpu::RenderPipeline,
}

/// Light to a picture: the screen's curve, and a grain finer than a step of colour so that no band shows.
const DEVELOP: &str = r"
@group(0) @binding(0) var a: texture_2d<f32>;
@group(0) @binding(1) var b: texture_2d<f32>;
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(i32(i & 1u) * 4 - 1), f32(i32(i >> 1u) * 4 - 1), 0.0, 1.0);
}
fn curve(c: vec3<f32>, at: vec2<f32>) -> vec3<f32> {
    let e = select(1.055 * pow(max(c, vec3(0.0)), vec3(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3(0.0031308));
    let grain = fract(52.9829189 * fract(dot(at, vec2(0.06711056, 0.00583715)))) - 0.5;
    return clamp(e + grain / 255.0, vec3(0.0), vec3(1.0));
}
@fragment fn table(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    return vec4(curve(textureLoad(a, vec2<i32>(at.xy), 0).rgb, at.xy), 1.0);
}
@fragment fn record(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let c = textureLoad(a, vec2<i32>(at.xy), 0) + textureLoad(b, vec2<i32>(at.xy), 0);
    return vec4(curve(c.rgb / max(c.a, 0.001), at.xy), min(c.a, 1.0));
}
";

const LIGHT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const PICTURE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;

impl Gpu {
    /// A device of its own on the card that uses the least power; `None` without a real one.
    fn open() -> Option<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let rank = |adapter: &wgpu::Adapter| match adapter.get_info().device_type {
            wgpu::DeviceType::IntegratedGpu => Some(0),
            wgpu::DeviceType::DiscreteGpu => Some(1),
            wgpu::DeviceType::VirtualGpu | wgpu::DeviceType::Other => Some(2),
            wgpu::DeviceType::Cpu => None,
        };
        let adapter = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::VULKAN))
            .into_iter()
            .filter_map(|adapter| Some((rank(&adapter)?, adapter)))
            .min_by_key(|(rank, _)| *rank)?
            .1;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("psytify scene"),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        }))
        .ok()?;
        device.on_uncaptured_error(Arc::new(|error| eprintln!("psytify: scena 3D: {error}")));

        let picture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                picture(1),
                picture(2),
                picture(3),
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                picture(5),
            ],
        });
        let shared = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let module = |source: &'static str| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: None,
                source: wgpu::ShaderSource::Wgsl(source.into()),
            })
        };
        let (scene, develop) = (module(include_str!("table.wgsl")), module(DEVELOP));
        let pipeline = |module: &wgpu::ShaderModule, entry, format, blend, layout| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout,
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let mix = |src_factor, dst_factor| {
            let one = wgpu::BlendComponent { src_factor, dst_factor, operation: wgpu::BlendOperation::Add };
            Some(wgpu::BlendState { color: one, alpha: one })
        };
        let by_alpha = mix(wgpu::BlendFactor::SrcAlpha, wgpu::BlendFactor::OneMinusSrcAlpha);
        let by_weight = mix(wgpu::BlendFactor::Constant, wgpu::BlendFactor::OneMinusConstant);
        Some(Self {
            table: pipeline(&scene, "table", LIGHT_FORMAT, by_alpha, Some(&shared)),
            grooves: pipeline(&scene, "grooves", LIGHT_FORMAT, by_weight, Some(&shared)),
            turning: pipeline(&scene, "turning", LIGHT_FORMAT, by_weight, Some(&shared)),
            develop_table: pipeline(&develop, "table", PICTURE_FORMAT, None, None),
            develop_record: pipeline(&develop, "record", PICTURE_FORMAT, None, None),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                anisotropy_clamp: 8,
                ..Default::default()
            }),
            layout,
            device,
            queue,
        })
    }

    /// The things of a song on the card: its cover, its letters, its grooves and the mark on the deck. What the set before
    /// had already is kept: the grooves of a song heard for the first time change every few seconds.
    fn bind(&self, set: &Set, before: Option<(Arc<Set>, Bound)>) -> Bound {
        let srgb = wgpu::TextureFormat::Bgra8UnormSrgb;
        let (have, bound) = before.unzip();
        let (words, letters) = match &bound {
            Some(bound) if have.as_ref().is_some_and(|have| have.title == set.title) => {
                (bound.words.clone(), bound.letters)
            }
            _ => match super::letters::field(&set.title, crate::theme::GABARITO_BLACK) {
                Some(field) => {
                    let size = field.board();
                    let format = wgpu::TextureFormat::R16Float;
                    (self.texture(field.width, field.height, vec![field.data], format, 2), size)
                }
                None => {
                    (self.texture(1, 1, vec![vec![0, 0]], wgpu::TextureFormat::R16Float, 2), Board::default())
                }
            },
        };
        let cover = match &bound {
            Some(bound) if have.as_ref().is_some_and(|have| Arc::ptr_eq(&have.cover, &set.cover)) => {
                bound.cover.clone()
            }
            _ => self.texture(set.cover.width, set.cover.height, set.cover.smaller(), srgb, 4),
        };
        let mark = bound.map_or_else(
            || self.texture(set.mark.width, set.mark.height, set.mark.smaller(), PICTURE_FORMAT, 4),
            |bound| bound.mark,
        );
        let rings: Vec<u8> = set.grooves.iter().flat_map(|ring| [*ring, *ring, *ring, 255]).collect();
        #[allow(clippy::cast_possible_truncation)]
        let grooves =
            self.texture(set.grooves.len() as u32, 1, vec![rings], wgpu::TextureFormat::Rgba8Unorm, 4);
        let numbers = [(); 3].map(|()| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: ((NUMBERS + 1) * 16) as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        let groups = [0, 1, 2].map(|ix: usize| {
            let view = |binding, view| wgpu::BindGroupEntry {
                binding,
                resource: wgpu::BindingResource::TextureView(view),
            };
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: numbers[ix].as_entire_binding() },
                    view(1, &cover),
                    view(2, &words),
                    view(3, &grooves),
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    view(5, &mark),
                ],
            })
        });
        Bound { letters, words, cover, mark, numbers, groups }
    }

    /// A picture on the card with its smaller versions, `bytes` a pixel.
    fn texture(
        &self,
        width: u32,
        height: u32,
        levels: Vec<Vec<u8>>,
        format: wgpu::TextureFormat,
        bytes: u32,
    ) -> wgpu::TextureView {
        let size = |level: usize| wgpu::Extent3d {
            width: (width >> level).max(1),
            height: (height >> level).max(1),
            depth_or_array_layers: 1,
        };
        #[allow(clippy::cast_possible_truncation)]
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: size(0),
            mip_level_count: levels.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (level, data) in levels.iter().enumerate() {
            let size = size(level);
            #[allow(clippy::cast_possible_truncation)]
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo { mip_level: level as u32, ..texture.as_image_copy() },
                data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes * size.width),
                    rows_per_image: Some(size.height),
                },
                size,
            );
        }
        texture.create_view(&wgpu::TextureViewDescriptor::default())
    }

    fn canvas(
        &self,
        size: (u32, u32),
        format: wgpu::TextureFormat,
        usage: wgpu::TextureUsages,
    ) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: usage | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
    }

    fn reader(&self, size: (u32, u32)) -> Reader {
        let picture = self.canvas(size, PICTURE_FORMAT, wgpu::TextureUsages::COPY_SRC);
        let stride = (size.0 * 4).div_ceil(256) * 256;
        Reader {
            size,
            stride,
            view: picture.create_view(&Default::default()),
            picture,
            buffer: self.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: u64::from(stride) * u64::from(size.1),
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
        }
    }

    fn targets(&self, table: &Table) -> Targets {
        let (size, record) = (table.view.size, table.view.record_box());
        let light = |size| {
            self.canvas(size, LIGHT_FORMAT, wgpu::TextureUsages::TEXTURE_BINDING)
                .create_view(&Default::default())
        };
        let small = (record[2], record[3]);
        let (table, grooves, label) = (light(size), light(small), light(small));
        let develop = |pipeline: &wgpu::RenderPipeline, views: &[&wgpu::TextureView]| {
            #[allow(clippy::cast_possible_truncation)]
            let entries: Vec<_> = views
                .iter()
                .enumerate()
                .map(|(ix, view)| wgpu::BindGroupEntry {
                    binding: ix as u32,
                    resource: wgpu::BindingResource::TextureView(view),
                })
                .collect();
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(0),
                entries: &entries,
            })
        };
        Targets {
            size,
            record,
            develop_table: develop(&self.develop_table, &[&table]),
            develop_record: develop(&self.develop_record, &[&grooves, &label]),
            table,
            grooves,
            label,
            table_out: self.reader(size),
            record_out: self.reader(small),
        }
    }

    /// The numbers of a pass, in the buffer `ix`.
    #[allow(clippy::too_many_arguments)]
    fn write(
        &self,
        bound: &Bound,
        ix: usize,
        table: &Table,
        turn: f32,
        bass: f32,
        pass: u32,
        weight: f32,
        extra: [f32; 4],
    ) {
        let mut p = table.numbers(turn, bass);
        p[15] = extra;
        let size = table.view.size;
        let head = [size.0 as f32, size.1 as f32, pass as f32, weight];
        let bytes: Vec<u8> = std::iter::once(head).chain(p).flatten().flat_map(f32::to_le_bytes).collect();
        self.queue.write_buffer(&bound.numbers[ix], 0, &bytes);
    }

    fn pass<'a>(
        encoder: &'a mut wgpu::CommandEncoder,
        view: &'a wgpu::TextureView,
        clear: bool,
    ) -> wgpu::RenderPass<'a> {
        let load = if clear { wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT) } else { wgpu::LoadOp::Load };
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        })
    }

    /// Rows of one pass of the table (all of them without `rows`) into its average.
    fn encode_table(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        targets: &Targets,
        bound: &Bound,
        job: &Job,
        rows: Option<u32>,
    ) {
        self.write(
            bound,
            0,
            &job.table,
            0.0,
            0.0,
            job.passes,
            1.0 / (job.passes as f32 + 1.0),
            [SAMPLES, 0.0, 0.0, 0.0],
        );
        let mut pass = Self::pass(encoder, &targets.table, job.passes == 0 && job.row == 0);
        pass.set_pipeline(&self.table);
        pass.set_bind_group(0, &bound.groups[0], &[]);
        if let Some(rows) = rows {
            let top = job.row.min(targets.size.1 - 1);
            pass.set_scissor_rect(0, top, targets.size.0, rows.min(targets.size.1 - top));
        }
        pass.draw(0..3, 0..1);
    }

    /// A whole pass of the table, waited for: the device never has more than one queued, so the window's own frames are
    /// not kept waiting behind them.
    fn trace_table(&self, targets: &Targets, bound: &Bound, job: &Job) {
        let mut encoder = self.device.create_command_encoder(&Default::default());
        self.encode_table(&mut encoder, targets, bound, job, None);
        self.queue.submit([encoder.finish()]);
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
    }

    fn develop(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::RenderPipeline,
        group: &wgpu::BindGroup,
        out: &Reader,
    ) {
        {
            let mut pass = Self::pass(encoder, &out.view, true);
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
        encoder.copy_texture_to_buffer(
            out.picture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &out.buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(out.stride),
                    rows_per_image: Some(out.size.1),
                },
            },
            wgpu::Extent3d { width: out.size.0, height: out.size.1, depth_or_array_layers: 1 },
        );
    }

    /// The table as it is now, developed.
    fn read_table(&self, targets: &Targets) -> Option<Picture> {
        let mut encoder = self.device.create_command_encoder(&Default::default());
        self.develop(&mut encoder, &self.develop_table, &targets.develop_table, &targets.table_out);
        self.queue.submit([encoder.finish()]);
        self.read(&targets.table_out)
    }

    /// One frame of the record, developed, with some rows of the table under it.
    fn trace_frame(
        &self,
        targets: &Targets,
        bound: &Bound,
        frame: &Frame,
        table: Option<(&Job, u32)>,
    ) -> Option<Picture> {
        let mut encoder = self.device.create_command_encoder(&Default::default());
        if let Some((job, rows)) = table {
            self.encode_table(&mut encoder, targets, bound, job, Some(rows));
        }
        let [x, y, ..] = targets.record;
        let first = frame.count == 0;
        for (ix, pipeline, view, samples, weight) in [
            (1, &self.grooves, &targets.grooves, GROOVES, frame.weight),
            (2, &self.turning, &targets.label, TURNING, frame.label),
        ] {
            let extra = [samples, x as f32, y as f32, 0.0];
            self.write(bound, ix, &frame.table, frame.angle, frame.bass, frame.count, weight, extra);
            let mut pass = Self::pass(&mut encoder, view, first);
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &bound.groups[ix], &[]);
            let weight = f64::from(weight);
            pass.set_blend_constant(wgpu::Color { r: weight, g: weight, b: weight, a: weight });
            if ix == 2 {
                let [lx, ly, lw, lh] = frame.table.view.label_box();
                let (lx, ly) = (lx.saturating_sub(x), ly.saturating_sub(y));
                let [_, _, w, h] = targets.record;
                if lx < w && ly < h {
                    pass.set_scissor_rect(lx, ly, lw.min(w - lx), lh.min(h - ly));
                }
            }
            pass.draw(0..3, 0..1);
        }
        self.develop(&mut encoder, &self.develop_record, &targets.develop_record, &targets.record_out);
        self.queue.submit([encoder.finish()]);
        self.read(&targets.record_out)
    }

    /// Waits for a picture and copies it out; `None` when the device is gone.
    fn read(&self, out: &Reader) -> Option<Picture> {
        out.buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        self.device.poll(wgpu::PollType::wait_indefinitely()).ok()?;
        let line = (out.size.0 * 4) as usize;
        let mut data = Vec::with_capacity(line * out.size.1 as usize);
        {
            let view = out.buffer.slice(..).get_mapped_range().ok()?;
            for row in view.chunks_exact(out.stride as usize) {
                data.extend_from_slice(&row[..line]);
            }
        }
        out.buffer.unmap();
        Some(Picture { width: out.size.0, height: out.size.1, data })
    }
}
