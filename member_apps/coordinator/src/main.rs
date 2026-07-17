use axum::{routing::{get, post}, Json, Router, Extension};
use std::sync::{Arc, Mutex};
use tower_http::cors::CorsLayer;
use tracer::{RenderChunk, ChunkResult};
use std::time::Instant;
use glam::Vec3;

struct AppState {
    render_id: usize,
    task_queue: Vec<RenderChunk>,
    image_buffer: Vec<u8>, 
    width: u32,
    height: u32,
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
}

#[tokio::main]
async fn main() {
    let width = 800;
    let height = 600;
    let chunk_size = 32;
    
    let mut task_queue = Vec::new();
    let mut id = 0;
    let render_id = 0;

    let initial_lookfrom = Vec3::new(0.0, 0.0, 0.0);
    let initial_lookat = Vec3::new(0.0, 0.0, -1.0);
    let initial_vfov = 40.0;
    let initial_samples = 15;
    
    // Generate the grid of chunks
    for y in (0..height).step_by(chunk_size) {
        for x in (0..width).step_by(chunk_size) {
            task_queue.push(RenderChunk {
                id,
                render_id,
                start_x: x,
                start_y: y,
                width: std::cmp::min(chunk_size as u32, width - x),
                height: std::cmp::min(chunk_size as u32, height - y),
                total_width: width,
                total_height: height,
                camera_lookfrom: initial_lookfrom,
                camera_lookat: initial_lookat,
                camera_vfov: initial_vfov,
                samples: initial_samples,
            });
            id += 1;
        }
    }
    let total_chunks = task_queue.len();
    let state = Arc::new(Mutex::new(AppState {
        render_id,
        task_queue,
        image_buffer: vec![0; (width * height * 3) as usize],
        width,
        height,
        total_chunks,
        completed_chunks: 0,
        rendering_active: false,
        start_time: None,
        end_time: None,
        total_worker_time_ms: 0,
        camera_lookfrom: initial_lookfrom,
        camera_lookat: initial_lookat,
        camera_vfov: initial_vfov,
        samples: initial_samples,
    }));

    let app = Router::new()
        .route("/api/request-task", get(get_task))
        .route("/api/submit-task", post(submit_task))
        .route("/api/image", get(get_image))
        .route("/api/stats", get(get_stats))
        .route("/api/start", post(start_render))
        .route("/api/pause", post(pause_render)) 
        .route("/api/camera", post(update_camera))
        .layer(CorsLayer::permissive())
        .layer(Extension(state));

    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await.unwrap();
    println!("Coordinator live on port 3000! Chunks generated: {}", id);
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
    
    if let Some(mut chunk) = state.task_queue.pop() {
        chunk.camera_lookfrom = state.camera_lookfrom;
        chunk.camera_lookat = state.camera_lookat;
        chunk.camera_vfov = state.camera_vfov;
        chunk.samples = state.samples;
        Json(Some(chunk))
    } else {
        Json(None)
    }
}

async fn submit_task(
    Extension(state): Extension<Arc<Mutex<AppState>>>,
    Json(result): Json<ChunkResult>
) -> Json<String> {
    let mut state = state.lock().unwrap();

    if result.render_id != state.render_id {
        return Json("STALE_IGNORE".to_string());
    }

    // Look up the chunk from your state configuration or use data sent back
    // Assuming you add matching structural fields or find the task by ID:
    // For now, let's look up the chunk dimensions from the original task if needed,
    // or pass start_x/start_y directly in ChunkResult. 
    // To keep it simple, look it up by ID:
    
    let chunk_size = 32; // Must match your new allocation size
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

// Serve the raw pixel bytes back to the frontend
async fn get_image(Extension(state): Extension<Arc<Mutex<AppState>>>) -> Vec<u8> {
    let state = state.lock().unwrap();
    state.image_buffer.clone()
}


use serde::Serialize;

#[derive(Serialize)]
struct ClusterStats {
    progress: f32,
    completed: usize,
    total: usize,
    total_time_ms: u64,
    avg_chunk_time_ms: f32,
}

async fn get_stats(Extension(state): Extension<Arc<Mutex<AppState>>>) -> Json<ClusterStats> {
    let state = state.lock().unwrap();
    let progress = (state.completed_chunks as f32 / state.total_chunks as f32) * 100.0;
    
    // Calculate total layout duration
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

// Update the deserialization payload to catch the frontend parameters
#[derive(serde::Deserialize)]
struct CameraPayload {
    lookfrom: [f32; 3],
    vfov: f32,
    samples: u32, // Matches the frontend JSON payload
}

async fn update_camera(
    Extension(state): Extension<Arc<Mutex<AppState>>>,
    Json(payload): Json<CameraPayload>
) -> Json<String> {
    let mut state = state.lock().unwrap();
    
    state.camera_lookfrom = Vec3::from_array(payload.lookfrom);
    state.camera_vfov = payload.vfov; 
    state.samples = payload.samples; // Update core state sample rate
    
    state.completed_chunks = 0;
    state.render_id += 1;
    state.start_time = None;
    state.end_time = None;
    state.total_worker_time_ms = 0;

    let width = state.width;
    let height = state.height;
    let lookfrom = state.camera_lookfrom;
    let lookat = state.camera_lookat;
    let vfov = state.camera_vfov;
    let samples = state.samples;

    let current_render_id = state.render_id;
    let chunk_size = 32;

    state.task_queue.clear();
    let mut id = 0;
    for y in (0..height).step_by(chunk_size) {
        for x in (0..width).step_by(chunk_size) {
            state.task_queue.push(RenderChunk {
                id,
                render_id: current_render_id,
                start_x: x,
                start_y: y,
                width: std::cmp::min(chunk_size as u32, width - x),
                height: std::cmp::min(chunk_size as u32, height - y),
                total_width: width,
                total_height: height,
                camera_lookfrom: lookfrom,
                camera_lookat: lookat,
                camera_vfov: vfov,
                samples,
            });
            id += 1;
        }
    }
    
    Json("Camera and Sample parameters updated".to_string())
}