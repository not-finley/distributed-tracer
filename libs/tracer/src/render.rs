use glam::Vec3;
use serde::{Serialize, Deserialize};
use crate::scene::{Ray, Material, HitRecord, hit_world, Hittable, Sphere, Triangle, SceneObject, SceneMaterial};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct RenderChunk {
    pub id: usize,
    pub render_id: usize,
    pub start_x: u32,
    pub start_y: u32,
    pub width: u32,
    pub height: u32,
    pub total_width: u32,  
    pub total_height: u32,
    pub camera_lookfrom: Vec3,
    pub camera_lookat: Vec3,
    pub camera_vfov: f32,
    pub samples: u32,
    pub scene: Vec<SceneObject>,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct ChunkResult {
    pub chunk_id: usize,
    pub render_id: usize,
    pub pixels: Vec<Vec3>, 
    pub duration_ms: u64,
}

fn random_in_unit_sphere() -> Vec3 {
    loop {
        let p = Vec3::new(
            rand::random_range(-1.0..1.0),
            rand::random_range(-1.0..1.0),
            rand::random_range(-1.0..1.0),
        );
        if p.length_squared() < 1.0 {
            return p;
        }
    }
}

fn reflectance(cosine: f32, ref_idx: f32) -> f32 {
    let mut r0 = (1.0 - ref_idx) / (1.0 + ref_idx);
    r0 = r0 * r0;
    r0 + (1.0 - r0) * (1.0 - cosine).powi(5)
}

fn scatter(ray: &Ray, rec: &HitRecord) -> Option<(Vec3, Ray)> {
    match rec.material {
        Material::Matte { albedo } => {
            let scatter_direction = rec.normal + random_in_unit_sphere().normalize();
            let direction = if scatter_direction.abs_diff_eq(Vec3::ZERO, 1e-6) { rec.normal } else { scatter_direction };
            Some((albedo, Ray::new(rec.p, direction)))
        }
        Material::Metal { albedo, fuzz } => {
            let reflected = ray.direction.normalize() - 2.0 * ray.direction.normalize().dot(rec.normal) * rec.normal;
            let scattered = Ray::new(rec.p, reflected + fuzz.clamp(0.0, 1.0) * random_in_unit_sphere());
            if scattered.direction.dot(rec.normal) > 0.0 {
                Some((albedo, scattered))
            } else {
                None
            }
        }
        Material::Glass { index_of_refraction } => {
            let attenuation = Vec3::ONE;
            let refraction_ratio = if rec.front_face { 1.0 / index_of_refraction } else { index_of_refraction };

            let unit_direction = ray.direction.normalize();
            let cos_theta = (-unit_direction).dot(rec.normal).min(1.0);
            let sin_theta = (1.0 - cos_theta * cos_theta).sqrt();

            let cannot_refract = refraction_ratio * sin_theta > 1.0;
            
            let direction = if cannot_refract || reflectance(cos_theta, refraction_ratio) > rand::random_range(0.0..1.0) {
                unit_direction - 2.0 * unit_direction.dot(rec.normal) * rec.normal
            } else {
                let r_out_perp = refraction_ratio * (unit_direction + cos_theta * rec.normal);
                let r_out_parallel = -((1.0 - r_out_perp.length_squared()).abs().sqrt()) * rec.normal;
                r_out_perp + r_out_parallel
            };

            Some((attenuation, Ray::new(rec.p, direction)))
        }
    }
}

fn ray_color(ray: &Ray, world: &[Box<dyn Hittable>], depth: i32) -> Vec3 {
    if depth <= 0 {
        return Vec3::ZERO;
    }

    if let Some(rec) = hit_world(world, ray, 0.001, f32::INFINITY) {
        if let Some((attenuation, scattered)) = scatter(ray, &rec) {
            return attenuation * ray_color(&scattered, world, depth - 1);
        }
        return Vec3::ZERO;
    }

    let unit_direction = ray.direction.normalize();
    let t = 0.5 * (unit_direction.y + 1.0);
    (1.0 - t) * Vec3::new(1.0, 1.0, 1.0) + t * Vec3::new(0.5, 0.7, 1.0)
}

fn convert_material(mat: &SceneMaterial) -> Material {
    match mat {
        SceneMaterial::Matte { albedo } => Material::Matte { albedo: Vec3::from_array(*albedo) },
        SceneMaterial::Metal { albedo, fuzz } => Material::Metal { albedo: Vec3::from_array(*albedo), fuzz: *fuzz },
        SceneMaterial::Glass { index_of_refraction } => Material::Glass { index_of_refraction: *index_of_refraction },
    }
}

pub fn render_chunk(chunk: &RenderChunk) -> ChunkResult {
    let start_time = std::time::Instant::now();
    let width = chunk.width as usize;
    let height = chunk.height as usize;
    
    let mut noisy_buffer = vec![Vec3::ZERO; width * height];

    let samples_per_pixel = chunk.samples;
    let max_depth = 10;         

    let lookfrom = chunk.camera_lookfrom;
    let lookat = chunk.camera_lookat;
    let vup = Vec3::new(0.0, 1.0, 0.0);
    let vfov = chunk.camera_vfov;

    let theta = vfov.to_radians();
    let h = (theta / 2.0).tan();
    let viewport_height = 2.0 * h;
    let viewport_width = viewport_height * (chunk.total_width as f32 / chunk.total_height as f32);

    let w = (lookfrom - lookat).normalize();
    let u_axis = vup.cross(w).normalize();
    let v_axis = w.cross(u_axis);

    let horizontal = viewport_width * u_axis;
    let vertical = viewport_height * v_axis;
    let lower_left_corner = lookfrom - horizontal / 2.0 - vertical / 2.0 - w;

    let mut world: Vec<Box<dyn Hittable>> = Vec::new();
    for obj in &chunk.scene {
        match obj {
            SceneObject::Sphere { center, radius, material } => {
                world.push(Box::new(Sphere::new(Vec3::from_array(*center), *radius, convert_material(material))));
            }
            SceneObject::Triangle { v0, v1, v2, material } => {
                world.push(Box::new(Triangle {
                    v0: Vec3::from_array(*v0),
                    v1: Vec3::from_array(*v1),
                    v2: Vec3::from_array(*v2),
                    material: convert_material(material),
                }));
            }
        }
    }

    // Core Ray Tracing Loop
    for y in 0..height {
        let global_y = chunk.start_y + y as u32;
        for x in 0..width {
            let global_x = chunk.start_x + x as u32;
            let mut pixel_color = Vec3::ZERO;

            for _ in 0..samples_per_pixel {
                let u_jitter = rand::random_range(0.0..1.0);
                let v_jitter = rand::random_range(0.0..1.0);

                let u = (global_x as f32 + u_jitter) / (chunk.total_width - 1) as f32;
                let v = 1.0 - ((global_y as f32 + v_jitter) / (chunk.total_height - 1) as f32);
                
                let direction = lower_left_corner + u * horizontal + v * vertical - lookfrom;
                let ray = Ray::new(lookfrom, direction);
                
                pixel_color += ray_color(&ray, &world, max_depth);
            }

            let scale = 1.0 / samples_per_pixel as f32;
            noisy_buffer[y * width + x] = pixel_color * scale;
        }
    }

    let mut pixels = Vec::with_capacity(width * height);
    
    // Configuration options for our noise removal behavior
    let sigma_s: f32 = 4.0; // Spatial window scope (blur radius)
    let sigma_r: f32 = 0.15; // Color edge tolerance (lower preserves crisp profiles)
    let radius = 2_isize;

    for y in 0..height {
        for x in 0..width {
            let center_color = noisy_buffer[y * width + x];
            
            let mut sum_color = Vec3::ZERO;
            let mut sum_weight = 0.0;

            for dy in -radius..=radius {
                let ny = y as isize + dy;
                if ny < 0 || ny >= height as isize { continue; }

                for dx in -radius..=radius {
                    let nx = x as isize + dx;
                    if nx < 0 || nx >= width as isize { continue; }

                    let neighbor_color = noisy_buffer[(ny as usize) * width + (nx as usize)];

                    // Calculate distance factors
                    let spatial_dist_sq = (dx * dx + dy * dy) as f32;
                    let color_dist_sq = center_color.distance_squared(neighbor_color);

                    // Compute Gaussian weights
                    let weight_s = (-spatial_dist_sq / (2.0 * sigma_s * sigma_s)).exp();
                    let weight_r = (-color_dist_sq / (2.0 * sigma_r * sigma_r)).exp();
                    let weight = weight_s * weight_r;

                    sum_color += neighbor_color * weight;
                    sum_weight += weight;
                }
            }

            // Normalization safeguard
            let final_color = if sum_weight > 0.0 { sum_color / sum_weight } else { center_color };

            // Apply Gamma Correction
            let r = final_color.x.max(0.0).sqrt();
            let g = final_color.y.max(0.0).sqrt();
            let b = final_color.z.max(0.0).sqrt();

            pixels.push(Vec3::new(r, g, b));
        }
    }

    ChunkResult { 
        chunk_id: chunk.id, 
        render_id: chunk.render_id,
        pixels, 
        duration_ms: start_time.elapsed().as_millis() as u64 
    }
}