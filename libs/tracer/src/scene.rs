use glam::Vec3;

pub struct Ray {
    pub origin: Vec3,
    pub direction: Vec3,
}

impl Ray {
    pub fn new(origin: Vec3, direction: Vec3) -> Self {
        Self {
            origin,
            direction: direction.normalize(),
        }
    }

    pub fn at(&self, t: f32) -> Vec3 {
        self.origin + t * self.direction
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Material {
    Matte { albedo: Vec3 },
    Metal { albedo: Vec3, fuzz: f32 },
    Glass { index_of_refraction: f32 },
}

pub struct HitRecord {
    pub t: f32,
    pub p: Vec3,
    pub normal: Vec3,
    pub front_face: bool,
    pub material: Material,
}

pub struct Sphere {
    pub center: Vec3,
    pub radius: f32,
    pub material: Material,
}

impl Sphere {
    pub fn new(center: Vec3, radius: f32, material: Material) -> Self {
        Self { center, radius, material }
    }

    pub fn hit(&self, ray: &Ray, t_min: f32, t_max: f32) -> Option<HitRecord> {
        let oc = ray.origin - self.center;
        let a = ray.direction.length_squared();
        let half_b = oc.dot(ray.direction);
        let c = oc.length_squared() - self.radius * self.radius;
        let discriminant = half_b * half_b - a * c;

        if discriminant < 0.0 {
            return None;
        }

        let sqrtd = discriminant.sqrt();
        let mut root = (-half_b - sqrtd) / a;
        if root < t_min || t_max < root {
            root = (-half_b + sqrtd) / a;
            if root < t_min || t_max < root {
                return None;
            }
        }

        let p = ray.at(root);
        let outward_normal = (p - self.center) / self.radius;
        
        // Determine if ray is coming from outside or inside the sphere
        let front_face = ray.direction.dot(outward_normal) < 0.0;
        let normal = if front_face { outward_normal } else { -outward_normal };

        Some(HitRecord {
            t: root,
            p,
            normal,
            front_face,
            material: self.material,
        })
    }
}

// Helper function to find the closest object hit by a ray
pub fn hit_world(world: &[Sphere], ray: &Ray, t_min: f32, mut t_max: f32) -> Option<HitRecord> {
    let mut closest_hit = None;

    for sphere in world {
        if let Some(rec) = sphere.hit(ray, t_min, t_max) {
            t_max = rec.t; // Narrow down range to find the absolute closest surface
            closest_hit = Some(rec);
        }
    }

    closest_hit
}