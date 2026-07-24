use axum::{routing::{get, post}, Json, Router, Extension};
use std::sync::{Arc, Mutex};
use tower_http::cors::CorsLayer;
use tracer::{ChunkResult, RenderChunk, scene::SceneObject};
use std::time::Instant;
use glam::Vec3;
use serde::Deserialize;

struct AppState {
    render_id: usize,
    task_queue: Vec<RenderChunk>,
    image_buffer: Vec<u8>, 
    width: u32,
    height: u32,
    chunk_size: u32,
    total_chunks: usize,    
    completed_chunks: usize,  
    rendering_active: bool,
    start_time: Option<Instant>,   
    end_time: Option<Instant>,       
    total_worker_time_ms: u64,
    camera_lookfrom: Vec3,
    camera_lookat: Vec3,
    camera_vfov: f32,
    samples: u32,
    scene: Vec<SceneObject>,
}

impl AppState {
    fn rebuild_tasks(&mut self) {
        self.render_id += 1;
        self.task_queue.clear();
        self.completed_chunks = 0;
        self.total_worker_time_ms = 0;
        self.start_time = None;
        self.end_time = None;
        self.image_buffer = vec![0; (self.width * self.height * 3) as usize];

        let mut id = 0;
        for y in (0..self.height).step_by(self.chunk_size as usize) {
            for x in (0..self.width).step_by(self.chunk_size as usize) {
                self.task_queue.push(RenderChunk {
                    id,
                    render_id: self.render_id,
                    start_x: x,
                    start_y: y,
                    width: std::cmp::min(self.chunk_size, self.width - x),
                    height: std::cmp::min(self.chunk_size, self.height - y),
                    total_width: self.width,
                    total_height: self.height,
                    camera_lookfrom: self.camera_lookfrom,
                    camera_lookat: self.camera_lookat,
                    camera_vfov: self.camera_vfov,
                    samples: self.samples,
                    scene: self.scene.clone(),
                });
                id += 1;
            }
        }
        self.total_chunks = self.task_queue.len();
    }
}

#[tokio::main]
async fn main() {
    let width = 800;
    let height = 600;
    let chunk_size = 32;

    let initial_lookfrom = Vec3::new(0.0, 0.0, 0.0);
    let initial_lookat = Vec3::new(0.0, 0.0, -1.0);
    let initial_vfov = 40.0;
    let initial_samples = 15;

    let initial_scene = vec![
        SceneObject::Sphere {
            center: [0.0, -100.5, -1.0],
            radius: 100.0,
            material: tracer::scene::SceneMaterial::Matte { albedo: [0.8, 0.8, 0.0] },
        },
        SceneObject::Sphere {
            center: [0.0, 0.0, -1.0],
            radius: 0.5,
            material: tracer::scene::SceneMaterial::Matte { albedo: [0.7, 0.3, 0.3] },
        },
        SceneObject::Triangle {
            v0: [-0.5, 0.5, -1.0],
            v1: [0.5, 0.5, -1.0],
            v2: [0.0, 1.5, -1.0],
            material: tracer::scene::SceneMaterial::Matte { albedo: [0.2, 0.5, 0.8] },
        },
    ];
    
    let mut app_state = AppState {
        render_id: 0,
        task_queue: Vec::new(),
        image_buffer: vec![0; (width * height * 3) as usize],
        width,
        height,
        chunk_size,
        total_chunks: 0,
        completed_chunks: 0,
        rendering_active: false,
        start_time: None,
        end_time: None,
        total_worker_time_ms: 0,
        camera_lookfrom: initial_lookfrom,
        camera_lookat: initial_lookat,
        camera_vfov: initial_vfov,
        samples: initial_samples,
        scene: initial_scene,
    };

    app_state.rebuild_tasks();
    let state = Arc::new(Mutex::new(app_state));

    let app = Router::new()
        .route("/api/request-task", get(get_task))
        .route("/api/submit-task", post(submit_task))
        .route("/api/image", get(get_image))
        .route("/api/stats", get(get_stats))
        .route("/api/start", post(start_render))
        .route("/api/pause", post(pause_render)) 
        .route("/api/camera", post(update_camera))
        .route("/api/scene", get(get_scene).post(update_scene))
        .layer(CorsLayer::permissive())
        .layer(Extension(state));

    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await.unwrap();
    println!("Coordinator live on port 3000!");
    axum::serve(listener, app).await.unwrap();
}

async fn get_task(Extension(state): Extension<Arc<Mutex<AppState>>>) -> Json<Option<RenderChunk>> {
    let mut state = state.lock().unwrap();
    if !state.rendering_active {
        return Json(None);
    }
    
    if state.start_time.is_none() && !state.task_queue.is_empty() {
        state.start_time = Some(Instant::now());
    }
    
    Json(state.task_queue.pop())
}

async fn submit_task(
    Extension(state): Extension<Arc<Mutex<AppState>>>,
    Json(result): Json<ChunkResult>
) -> Json<String> {
    let mut state = state.lock().unwrap();

    if result.render_id != state.render_id {
        return Json("STALE_IGNORE".to_string());
    }

    let chunk_size = state.chunk_size;
    let chunks_per_row = (state.width + chunk_size - 1) / chunk_size;
    let chunk_x = (result.chunk_id as u32 % chunks_per_row) * chunk_size;
    let chunk_y = (result.chunk_id as u32 / chunks_per_row) * chunk_size;
    
    let c_width = std::cmp::min(chunk_size, state.width - chunk_x);
    let c_height = std::cmp::min(chunk_size, state.height - chunk_y);

    let mut pixel_idx = 0;
    for y in 0..c_height {
        for x in 0..c_width {
            let global_x = chunk_x + x;
            let global_y = chunk_y + y;
            let buffer_pos = ((global_y * state.width + global_x) * 3) as usize;
            
            if buffer_pos + 2 < state.image_buffer.len() {
                let color = result.pixels[pixel_idx];
                state.image_buffer[buffer_pos]     = (color.x * 255.0) as u8;
                state.image_buffer[buffer_pos + 1] = (color.y * 255.0) as u8;
                state.image_buffer[buffer_pos + 2] = (color.z * 255.0) as u8;
            }
            pixel_idx += 1;
        }
    }

    state.completed_chunks += 1; 
    state.total_worker_time_ms += result.duration_ms;
    if state.completed_chunks == state.total_chunks {
        state.end_time = Some(Instant::now());
    }

    Json("OK".to_string())
}

async fn get_image(Extension(state): Extension<Arc<Mutex<AppState>>>) -> Vec<u8> {
    let state = state.lock().unwrap();
    state.image_buffer.clone()
}

#[derive(serde::Serialize)]
struct ClusterStats {
    progress: f32,
    completed: usize,
    total: usize,
    total_time_ms: u64,
    avg_chunk_time_ms: f32,
}

async fn get_stats(Extension(state): Extension<Arc<Mutex<AppState>>>) -> Json<ClusterStats> {
    let state = state.lock().unwrap();
    let progress = if state.total_chunks > 0 {
        (state.completed_chunks as f32 / state.total_chunks as f32) * 100.0
    } else {
        0.0
    };
    
    let total_time_ms = match (state.start_time, state.end_time) {
        (Some(start), Some(end)) => end.duration_since(start).as_millis() as u64,
        (Some(start), None) => start.elapsed().as_millis() as u64,
        _ => 0,
    };

    let avg_chunk_time_ms = if state.completed_chunks == 0 {
        0.0
    } else {
        state.total_worker_time_ms as f32 / state.completed_chunks as f32
    };

    Json(ClusterStats {
        progress,
        completed: state.completed_chunks,
        total: state.total_chunks,
        total_time_ms,
        avg_chunk_time_ms,
    })
}

async fn start_render(Extension(state): Extension<Arc<Mutex<AppState>>>) -> Json<String> {
    let mut state = state.lock().unwrap();
    state.rendering_active = true;
    Json("Started".to_string())
}

async fn pause_render(Extension(state): Extension<Arc<Mutex<AppState>>>) -> Json<String> {
    let mut state = state.lock().unwrap();
    state.rendering_active = false;
    Json("Paused".to_string())
}

#[derive(Deserialize)]
struct CameraPayload {
    lookfrom: [f32; 3],
    vfov: f32,
    samples: u32,
}

async fn update_camera(
    Extension(state): Extension<Arc<Mutex<AppState>>>,
    Json(payload): Json<CameraPayload>
) -> Json<String> {
    let mut state = state.lock().unwrap();
    state.camera_lookfrom = Vec3::from_slice(&payload.lookfrom);
    state.camera_vfov = payload.vfov;
    state.samples = payload.samples;
    state.rebuild_tasks();
    state.rendering_active = true;
    Json("Camera updated".to_string())
}

async fn get_scene(Extension(state): Extension<Arc<Mutex<AppState>>>) -> Json<Vec<SceneObject>> {
    let state = state.lock().unwrap();
    Json(state.scene.clone())
}

async fn update_scene(
    Extension(state): Extension<Arc<Mutex<AppState>>>,
    Json(new_scene): Json<Vec<SceneObject>>
) -> Json<String> {
    let mut state = state.lock().unwrap();
    state.scene = new_scene;
    state.rebuild_tasks();
    state.rendering_active = true;
    Json("Scene updated".to_string())
}