use tracer::RenderChunk;
use std::env;
use std::time::Instant;

#[tokio::main]
async fn main() {
    // Read the ID passed by the bash script, defaulting to "X" if run standalone
    let worker_id = env::var("WORKER_ID").unwrap_or_else(|_| "X".to_string());
    
    println!("[Worker #{}] Spinning up... Connecting to http://127.0.0.1:3000", worker_id);
    
    let coordinator_url = "http://10.0.0.48:3000";
    let client = reqwest::Client::new();

    loop {
        let res: Option<RenderChunk> = client.get(format!("{}/api/request-task", coordinator_url))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();

        match res {
            Some(chunk) => {
                println!("[Worker #{}] Processing chunk {}...", worker_id, chunk.id);

                let start_time = Instant::now();
                let mut result = tracer::render_chunk(&chunk); 
                let elapsed = start_time.elapsed().as_millis() as u64;

                println!("[Worker #{}] Done in {}ms", worker_id, elapsed);
                
                result.duration_ms = elapsed; 
                
                client.post(format!("{}/api/submit-task", coordinator_url))
                    .json(&result)
                    .send()
                    .await
                    .unwrap();
            }
            None => {
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            }
        }
    }
}