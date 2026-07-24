use glam::Vec3;
use serde::{Serialize, Deserialize};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum SceneMaterial {
    Matte { albedo: [f32; 3] },
    Metal { albedo: [f32; 3], fuzz: f32 },
    Glass { index_of_refraction: f32 },
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "shape", rename_all = "lowercase")]
pub enum SceneObject {
    Sphere {
        center: [f32; 3],
        radius: f32,
        material: SceneMaterial,
    },
    Triangle {
        v0: [f32; 3],
        v1: [f32; 3],
        v2: [f32; 3],
        material: SceneMaterial,
    },
}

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

pub trait Hittable: Send + Sync {
    fn hit(&self, ray: &Ray, t_min: f32, t_max: f32) -> Option<HitRecord>;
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

impl Hittable for Sphere {
    fn hit(&self, ray: &Ray, t_min: f32, t_max: f32) -> Option<HitRecord> {
        self.hit(ray, t_min, t_max)
    }
}

pub struct Triangle {
    pub v0: Vec3, pub v1: Vec3, pub v2: Vec3,
    pub material: Material,
}

impl Hittable for Triangle {
    fn hit(&self, ray: &Ray, t_min: f32, t_max: f32) -> Option<HitRecord> {
        let edge1 = self.v1 - self.v0;
        let edge2 = self.v2 - self.v0;
        let h = ray.direction.cross(edge2);
        let a = edge1.dot(h);

        if a.abs() < 1e-6 { return None; } // Ray parallel to triangle

        let f = 1.0 / a;
        let s = ray.origin - self.v0;
        let u = f * s.dot(h);
        if u < 0.0 || u > 1.0 { return None; }

        let q = s.cross(edge1);
        let v = f * ray.direction.dot(q);
        if v < 0.0 || u + v > 1.0 { return None; }

        let t = f * edge2.dot(q);
        if t > t_min && t < t_max {
            let normal = edge1.cross(edge2).normalize();
            let front_face = ray.direction.dot(normal) < 0.0;
            return Some(HitRecord {
                t,
                p: ray.at(t),
                normal: if front_face { normal } else { -normal },
                front_face,
                material: self.material,
            });
        }
        None
    }
}

// Helper function to find the closest object hit by a ray
pub fn hit_world(world: &[Box<dyn Hittable>], ray: &Ray, t_min: f32, mut t_max: f32) -> Option<HitRecord> {
    let mut closest_hit = None;
    for object in world {
        if let Some(rec) = object.hit(ray, t_min, t_max) {
            t_max = rec.t;
            closest_hit = Some(rec);
        }
    }
    closest_hit
}