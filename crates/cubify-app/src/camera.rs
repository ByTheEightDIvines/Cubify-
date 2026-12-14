pub type Mat4 = [f32; 16];

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn norm(a: [f32; 3]) -> [f32; 3] {
    let l = dot(a, a).sqrt().max(1e-12);
    [a[0] / l, a[1] / l, a[2] / l]
}

pub fn mul(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut r = [0.0; 16];
    for c in 0..4 {
        for row in 0..4 {
            let mut s = 0.0;
            for k in 0..4 {
                s += a[k * 4 + row] * b[c * 4 + k];
            }
            r[c * 4 + row] = s;
        }
    }
    r
}

pub fn perspective(fovy: f32, aspect: f32, near: f32, far: f32) -> Mat4 {
    let f = 1.0 / (fovy / 2.0).tan();
    [f / aspect, 0.0, 0.0, 0.0, 0.0, f, 0.0, 0.0, 0.0, 0.0, far / (near - far), -1.0, 0.0, 0.0, near * far / (near - far), 0.0]
}

pub fn orthographic(hw: f32, hh: f32, near: f32, far: f32) -> Mat4 {
    [1.0 / hw, 0.0, 0.0, 0.0, 0.0, 1.0 / hh, 0.0, 0.0, 0.0, 0.0, 1.0 / (near - far), 0.0, 0.0, 0.0, near / (near - far), 1.0]
}

const ORTHO_BACK: f32 = 200_000.0;

pub fn look_at(eye: [f32; 3], target: [f32; 3]) -> Mat4 {
    let z = norm(sub(eye, target));
    let mut x = cross([0.0, 1.0, 0.0], z);
    if dot(x, x) < 1e-12 {
        x = [1.0, 0.0, 0.0];
    }
    let x = norm(x);
    let y = cross(z, x);
    [x[0], y[0], z[0], 0.0, x[1], y[1], z[1], 0.0, x[2], y[2], z[2], 0.0, -dot(x, eye), -dot(y, eye), -dot(z, eye), 1.0]
}

#[derive(Debug, Clone)]
pub struct Camera {
    pub target: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub fovy: f32,
    pub ortho: bool,
    /// How fast W A S D / Q E fly, in game units a second (Link is 163 tall). Shift = 3x.
    pub fly_speed: f32,
}

pub const DEFAULT_FLY_SPEED: f32 = 3000.0;
pub const FLY_SPEED_RANGE: (f32, f32) = (20.0, 200_000.0);

impl Default for Camera {
    fn default() -> Self {
        Self { target: [0.0, 0.0, 0.0], yaw: 0.8, pitch: 0.35, distance: 2000.0, fovy: 50f32.to_radians(), ortho: false, fly_speed: DEFAULT_FLY_SPEED }
    }
}

impl Camera {
    pub fn eye(&self) -> [f32; 3] {
        let cp = self.pitch.cos();
        [
            self.target[0] + self.distance * cp * self.yaw.sin(),
            self.target[1] + self.distance * self.pitch.sin(),
            self.target[2] + self.distance * cp * self.yaw.cos(),
        ]
    }

    pub fn basis(&self) -> ([f32; 3], [f32; 3], [f32; 3]) {
        let f = norm(sub(self.target, self.eye()));
        let r = norm(cross(f, [0.0, 1.0, 0.0]));
        let u = cross(r, f);
        (f, r, u)
    }

    pub fn view(&self) -> Mat4 {
        look_at(self.eye(), self.target)
    }

    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        let near = (self.distance / 400.0).max(1.0);
        let far = 400_000.0;
        if self.ortho {
            let hh = self.half_height();
            return mul(&orthographic(hh * aspect, hh, -ORTHO_BACK, far), &look_at(self.eye(), self.target));
        }
        mul(&perspective(self.fovy, aspect, near, far), &look_at(self.eye(), self.target))
    }

    pub fn half_height(&self) -> f32 {
        self.distance * (self.fovy / 2.0).tan()
    }

    pub fn world_per_px(&self, at: [f32; 3], h: f32) -> f32 {
        let d = if self.ortho {
            self.distance
        } else {
            let v = sub(self.eye(), at);
            dot(v, v).sqrt().max(1e-3)
        };
        2.0 * d * (self.fovy / 2.0).tan() / h.max(1.0)
    }

    pub fn set_angles(&mut self, yaw: f32, pitch: f32) {
        self.yaw = yaw;
        self.pitch = pitch.clamp(-1.55, 1.55);
    }

    pub fn look(&mut self, eye: [f32; 3], at: [f32; 3]) {
        let d = sub(eye, at);
        let dist = dot(d, d).sqrt().max(1e-3);
        self.target = at;
        self.distance = dist;
        self.yaw = d[0].atan2(d[2]);
        self.pitch = (d[1] / dist).clamp(-1.0, 1.0).asin().clamp(-1.55, 1.55);
    }

    pub fn project(&self, p: [f32; 3], w: f32, h: f32) -> ([f32; 2], bool) {
        let m = self.view_proj(w / h);
        let mut o = [0.0f32; 4];
        for r in 0..4 {
            o[r] = m[r] * p[0] + m[4 + r] * p[1] + m[8 + r] * p[2] + m[12 + r];
        }
        let front = o[3] > 1e-6;
        let iw = if o[3].abs() > 1e-9 { 1.0 / o[3] } else { 0.0 };
        ([(o[0] * iw * 0.5 + 0.5) * w, (0.5 - o[1] * iw * 0.5) * h], front)
    }

    pub fn ray(&self, x: f32, y: f32, w: f32, h: f32) -> ([f32; 3], [f32; 3]) {
        let (f, r, u) = self.basis();
        if self.ortho {
            let hh = self.half_height();
            let nx = (x / w * 2.0 - 1.0) * hh * (w / h);
            let ny = (1.0 - y / h * 2.0) * hh;
            let e = self.eye();
            let o = [0, 1, 2].map(|i| e[i] + r[i] * nx + u[i] * ny - f[i] * ORTHO_BACK);
            return (o, f);
        }
        let t = (self.fovy / 2.0).tan();
        let nx = (x / w * 2.0 - 1.0) * t * (w / h);
        let ny = (1.0 - y / h * 2.0) * t;
        (self.eye(), norm([f[0] + r[0] * nx + u[0] * ny, f[1] + r[1] * nx + u[1] * ny, f[2] + r[2] * nx + u[2] * ny]))
    }

    pub fn frame(&mut self, min: [f32; 3], max: [f32; 3]) {
        self.target = [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0, (min[2] + max[2]) / 2.0];
        self.distance = (dot(sub(max, min), sub(max, min)).sqrt() * 0.9).max(200.0);
    }

    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.yaw -= dx * 0.008;
        self.pitch = (self.pitch + dy * 0.008).clamp(-1.55, 1.55);
    }

    pub fn pan(&mut self, dx: f32, dy: f32) {
        let (_, r, u) = self.basis();
        let k = self.distance * 0.0015;
        for i in 0..3 {
            self.target[i] += (-r[i] * dx + u[i] * dy) * k;
        }
    }

    /// Scroll while holding the right mouse button: faster / slower flying (like Blender's fly mode).
    pub fn scale_fly_speed(&mut self, scroll: f32) {
        self.fly_speed = (self.fly_speed * (scroll * 0.004).exp()).clamp(FLY_SPEED_RANGE.0, FLY_SPEED_RANGE.1);
    }

    pub fn zoom(&mut self, scroll: f32) {
        self.distance = (self.distance * (-scroll * 0.002).exp()).clamp(1.0, 1_000_000.0);
    }

    pub fn fly(&mut self, forward: f32, right: f32, up: f32, dt: f32, fast: bool) {
        let (f, r, _) = self.basis();
        let speed = self.fly_speed.clamp(FLY_SPEED_RANGE.0, FLY_SPEED_RANGE.1) * if fast { 3.0 } else { 1.0 } * dt;
        for i in 0..3 {
            self.target[i] += (f[i] * forward + r[i] * right) * speed;
        }
        self.target[1] += up * speed;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(m: &Mat4, p: [f32; 3]) -> [f32; 4] {
        let mut o = [0.0; 4];
        for r in 0..4 {
            o[r] = m[r] * p[0] + m[4 + r] * p[1] + m[8 + r] * p[2] + m[12 + r];
        }
        o
    }

    #[test]
    fn target_lands_mid_screen() {
        let c = Camera::default();
        let o = apply(&c.view_proj(1.5), c.target);
        assert!((o[0] / o[3]).abs() < 1e-4 && (o[1] / o[3]).abs() < 1e-4);
        let z = o[2] / o[3];
        assert!(z > 0.0 && z < 1.0);
    }

    #[test]
    fn look_project_and_ray_agree() {
        let mut c = Camera::default();
        c.look([300.0, 200.0, -150.0], [10.0, 50.0, 20.0]);
        let e = c.eye();
        assert!((e[0] - 300.0).abs() < 1e-2 && (e[1] - 200.0).abs() < 1e-2 && (e[2] + 150.0).abs() < 1e-2);
        let (px, front) = c.project([10.0, 50.0, 20.0], 640.0, 480.0);
        assert!(front && (px[0] - 320.0).abs() < 1e-2 && (px[1] - 240.0).abs() < 1e-2);
        let p = [60.0, 90.0, 0.0];
        let (px, _) = c.project(p, 640.0, 480.0);
        let (o, d) = c.ray(px[0], px[1], 640.0, 480.0);
        let v = sub(p, o);
        let along = dot(v, d);
        let miss = sub(v, [d[0] * along, d[1] * along, d[2] * along]);
        assert!(dot(miss, miss).sqrt() < 1e-2);
    }

    #[test]
    fn ortho_project_and_ray_agree() {
        let mut c = Camera::default();
        c.look([300.0, 200.0, -150.0], [10.0, 50.0, 20.0]);
        c.ortho = true;
        for p in [[10.0, 50.0, 20.0], [60.0, 90.0, 0.0], [900.0, 700.0, -600.0]] {
            let o = apply(&c.view_proj(640.0 / 480.0), p);
            let z = o[2] / o[3];
            assert!(z > 0.0 && z < 1.0, "depth {z}");
        }
        let (px, front) = c.project([10.0, 50.0, 20.0], 640.0, 480.0);
        assert!(front && (px[0] - 320.0).abs() < 1e-2 && (px[1] - 240.0).abs() < 1e-2);
        let p = [60.0, 90.0, 0.0];
        let (px, _) = c.project(p, 640.0, 480.0);
        let (o, d) = c.ray(px[0], px[1], 640.0, 480.0);
        let v = sub(p, o);
        let along = dot(v, d);
        assert!(along > 0.0);
        let miss = sub(v, [d[0] * along, d[1] * along, d[2] * along]);
        assert!(dot(miss, miss).sqrt() < 1e-1);
        let top = c.project([c.target[0] + c.basis().2[0] * c.half_height(), c.target[1] + c.basis().2[1] * c.half_height(), c.target[2] + c.basis().2[2] * c.half_height()], 640.0, 480.0).0;
        assert!(top[1].abs() < 1e-2, "top edge at {}", top[1]);
    }
}
