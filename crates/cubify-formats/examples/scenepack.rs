//! Packs the web viewer's example scenes (tools/web/demo_scenes.py writes what this reads) into the game's kind of
//! archives. The stream: 'A' name = a new archive, 'F' path bytes = a file as it is, 'M' path model = a .bmd built here.
use cubify_formats::{bmd, bmdw::*, rarc};

struct R(Vec<u8>, usize);
impl R {
    fn take(&mut self, n: usize) -> &[u8] {
        self.1 += n;
        &self.0[self.1 - n..self.1]
    }
    fn u8(&mut self) -> u8 {
        self.take(1)[0]
    }
    fn u32(&mut self) -> usize {
        u32::from_le_bytes(self.take(4).try_into().unwrap()) as usize
    }
    fn f32(&mut self) -> f32 {
        f32::from_le_bytes(self.take(4).try_into().unwrap())
    }
    fn blob(&mut self) -> Vec<u8> {
        let n = self.u32();
        self.take(n).to_vec()
    }
    fn text(&mut self) -> String {
        String::from_utf8(self.blob()).unwrap()
    }
}

fn save(out: &str, name: &str, files: &[(String, Vec<u8>)]) {
    let b = rarc::build("archive", files).expect(name);
    println!("{name}: {} files, {} bytes", files.len(), b.len());
    let p = std::path::Path::new(out).join(name);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, b).unwrap();
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut r = R(std::fs::read(&a[1]).unwrap(), 0);
    let mut arc: Option<(String, Vec<(String, Vec<u8>)>)> = None;
    while r.1 < r.0.len() {
        match r.u8() {
            b'A' => {
                if let Some((n, f)) = arc.take() {
                    save(&a[2], &n, &f);
                }
                arc = Some((r.text(), Vec::new()));
            }
            b'F' => {
                let f = (r.text(), r.blob());
                arc.as_mut().unwrap().1.push(f);
            }
            b'M' => {
                let path = r.text();
                let mut m = BuildModel::default();
                for _ in 0..r.u32() {
                    let (name, w, h, wrap) = (r.text(), r.u32(), r.u32(), r.u8());
                    m.textures.push(BuildTexture { name, width: w as u16, height: h as u16, wrap, rgba: r.blob() });
                }
                let mut fin = Vec::new();
                for _ in 0..r.u32() {
                    let (name, tex, alpha) = (r.text(), r.u32(), [AlphaMode::Opaque, AlphaMode::Cutout, AlphaMode::Blend][r.u8() as usize]);
                    m.materials.push(BuildMaterial { name, texture: Some(tex), cull: r.u8(), alpha });
                    let (scroll, add, scale) = (r.u8() != 0, r.u8() != 0, r.u8());
                    let glow = [0; 3].map(|_: i32| r.u32() as i16);
                    fin.push(Finish { scroll, add, glow, scale: Some(scale), mips: true });
                }
                for _ in 0..r.u32() {
                    let mut b = BuildMesh { material: r.u32(), ..Default::default() };
                    for _ in 0..r.u32() {
                        b.positions.push([0; 3].map(|_| r.f32()));
                        b.normals.push([0; 3].map(|_| r.f32()));
                        b.uvs.push([0; 2].map(|_| r.f32()));
                        b.colors.push([0; 4].map(|_| r.u8()));
                    }
                    for _ in 0..r.u32() {
                        b.tris.push([0; 3].map(|_| r.u32() as u32));
                    }
                    m.meshes.push(b);
                }
                let tris: usize = m.meshes.iter().map(|b| b.tris.len()).sum();
                let d = write_with(&m, &fin).expect(&path);
                bmd::read(&d, &path).expect(&path);
                println!("  {path}: {tris} triangles, {} bytes", d.len());
                arc.as_mut().unwrap().1.push((path, d));
            }
            x => panic!("bad record {x}"),
        }
    }
    if let Some((n, f)) = arc {
        save(&a[2], &n, &f);
    }
}
