//! Per-connection drag capabilities. Never deserialize a path from the peer.
use crate::{
    agent::{Agent, Grant},
    platform::{self, s},
    *,
};
use quinn::Connection;
use std::{
    ffi::{c_char, c_void, CStr},
    path::{Path, PathBuf},
};
use tokio::io::{AsyncReadExt, AsyncSeekExt};

#[derive(Default, Clone)]
pub struct Screen(Arc<Mutex<Option<(u32, V, Instant)>>>);
impl Screen {
    pub fn update(&self, index: u32, m: &V, age: Instant) {
        *self.0.lock().unwrap() = m.is_object().then(|| (index, m.clone(), age));
    }
    fn snapshot(&self, token: &str) -> Result<(u32, V)> {
        let (i, m, t) = self.0.lock().unwrap().clone().context("屏幕已关闭")?;
        ensure!(
            !token.is_empty() && m["token"] == token && t.elapsed().as_secs() < 30,
            "屏幕已变化"
        );
        Ok((i, m))
    }
    fn verify(&self, token: &str) -> Result<V> {
        let (i, m) = self.snapshot(token)?;
        let current = platform::geometry(i)?;
        for key in ["id", "x", "y", "width", "height", "scale"] {
            ensure!(m[key] == current[key], "屏幕已变化")
        }
        Ok(m)
    }
}
#[derive(Clone)]
struct Lease {
    screen: Screen,
    token: String,
    id: String,
    last: Instant,
}
impl Lease {
    fn check(&self, id: &str) -> Result<()> {
        ensure!(
            self.id == id && self.last.elapsed().as_secs() < 90,
            "拖放已失效"
        );
        self.screen.snapshot(&self.token)?;
        Ok(())
    }
}
fn checked(path: &Path) -> Result<std::fs::Metadata> {
    ensure!(path.is_absolute());
    for p in path.ancestors() {
        let m = p.symlink_metadata()?;
        ensure!(!m.is_symlink());
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            ensure!(m.file_attributes() & 0x400 == 0);
        }
    }
    Ok(path.metadata()?)
}
pub(crate) struct Destination {
    pub folder: PathBuf,
    name: String,
    lease: Lease,
}
impl Destination {
    pub fn check(&self) -> Result<()> {
        self.lease.screen.verify(&self.lease.token)?;
        ensure!(checked(&self.folder)?.is_dir());
        Ok(())
    }
    pub fn commit(&self, temp: &Path) -> Result<()> {
        self.check()?;
        publish(temp, &self.folder, &self.name)
    }
}
fn publish(temp: &Path, folder: &Path, name: &str) -> Result<()> {
    let path = Path::new(name);
    let stem = path
        .file_stem()
        .and_then(|n| n.to_str())
        .context("文件名无效")?;
    let suffix = &name[stem.len()..];
    for i in 0..10000 {
        let dest = if i == 0 {
            folder.join(name)
        } else {
            folder.join(format!("{stem} ({i}){suffix}"))
        };
        match std::fs::hard_link(temp, dest) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => bail!("无法保存到目标目录"),
        }
    }
    bail!("同名文件过多")
}
struct Source {
    path: PathBuf,
    size: u64,
    modified: std::time::SystemTime,
    file: Option<tokio::fs::File>,
}
pub(crate) struct References {
    screen: Option<Screen>,
    target: Option<(Lease, PathBuf)>,
    source: Option<(Lease, Vec<Source>, bool)>,
}
impl References {
    pub fn new(screen: Option<Screen>) -> Self {
        Self {
            screen,
            target: None,
            source: None,
        }
    }
    pub fn destination(&mut self, q: &V, name: &str) -> Result<Option<Destination>> {
        if q["targetId"].is_null() {
            return Ok(None);
        }
        let (lease, folder) = self.target.as_mut().context("目标已失效")?;
        lease.check(s(q, "targetId"))?;
        lease.last = Instant::now();
        Ok(Some(Destination {
            folder: folder.clone(),
            lease: lease.clone(),
            name: name.into(),
        }))
    }
    pub fn expire(&mut self) {
        if self
            .source
            .as_ref()
            .is_some_and(|(l, _, _)| l.last.elapsed().as_secs() >= 90)
        {
            self.source = None;
        }
        if self
            .target
            .as_ref()
            .is_some_and(|(l, _)| l.last.elapsed().as_secs() >= 90)
        {
            self.target = None;
        }
    }
    pub fn received(&mut self, dest: &Destination) {
        if let Some((lease, _)) = &mut self.target {
            if lease.id == dest.lease.id {
                lease.last = Instant::now();
            }
        }
    }
    pub async fn handle(&mut self, a: &Agent, c: &Connection, q: &V) -> Result<(V, Vec<u8>)> {
        let screen = self.screen.clone().context("disabled")?;
        let action = s(q, "action");
        if matches!(action, "drop_probe" | "drag_probe") {
            let token = s(q, "token");
            let m = screen.verify(token)?;
            let (x, y) = platform::point(&m, q, "x", "y")?;
            let folder = action == "drop_probe";
            let paths = tokio::task::spawn_blocking(move || probe(x, y, folder)).await?;
            ensure!(!paths.is_empty() && paths.len() <= 64);
            let id = B64.encode(random()?);
            let lease = Lease {
                screen,
                token: token.into(),
                id: id.clone(),
                last: Instant::now(),
            };
            lease.check(&id)?;
            if folder {
                let dir = &paths[0];
                ensure!(paths.len() == 1 && checked(dir)?.is_dir());
                let reply = json!({"targetId":id,"label":dir.file_name().and_then(|n|n.to_str()).context("folder")?});
                self.target = Some((lease, dir.clone()));
                return Ok((reply, vec![]));
            }
            let mut files = vec![];
            let mut items = vec![];
            for path in paths {
                let md = checked(&path)?;
                ensure!(md.is_file() && md.len() <= 8 << 30);
                let name =
                    transfer::filename(path.file_name().and_then(|n| n.to_str()).context("name")?)?;
                items.push(json!({"name":name,"size":md.len()}));
                files.push(Source {
                    path,
                    size: md.len(),
                    modified: md.modified()?,
                    file: None,
                });
            }
            self.source = Some((lease, files, false));
            return Ok((json!({"source":id,"items":items}), vec![]));
        }
        let (lease, files, prepared) = self.source.as_mut().context("missing")?;
        let id = s(q, "source");
        lease.check(id)?;
        lease.last = Instant::now();
        match action {
            "drag_cancel" => self.source = None,
            "drag_prepare" => {
                ensure!(!*prepared);
                *prepared = true;
            }
            "drag_fetch" if *prepared => {
                let f = files
                    .get_mut(platform::num(q, "index")? as usize)
                    .context("index")?;
                let offset = q["offset"].as_u64().context("offset")?;
                ensure!(offset <= f.size);
                if f.file.is_none() {
                    let title = format!(
                        "允许 {} 复制文件到其本机？\n{} · {} 字节",
                        c.remote_address().ip(),
                        f.path.display(),
                        f.size
                    );
                    tokio::select! {_=c.closed()=>bail!("closed"),r=a.ask(title,Grant::default(),false)=>{r?;}}
                    lease.check(id)?;
                    ensure!(checked(&f.path)?.is_file());
                    let file = tokio::fs::File::open(&f.path).await?;
                    let md = file.metadata().await?;
                    ensure!(md.is_file() && md.len() == f.size && md.modified()? == f.modified);
                    f.file = Some(file);
                }
                let file = f.file.as_mut().context("file")?;
                file.seek(std::io::SeekFrom::Start(offset)).await?;
                let mut data = vec![0; (f.size - offset).min(transfer::WINDOW as u64) as usize];
                file.read_exact(&mut data).await?;
                return Ok((json!({"digests":transfer::digests(&data)}), data));
            }
            _ => bail!("invalid drag"),
        }
        Ok((json!({"ok":true}), vec![]))
    }
}
extern "C" {
    fn desk_probe(
        x: i32,
        y: i32,
        folder: i32,
        data: *mut c_void,
        add: extern "C" fn(*mut c_void, *const c_char),
    );
    fn desk_drag(data: *mut c_void, n: i32, names: *const *const c_char, sizes: *const u64);
}
fn probe(x: i32, y: i32, folder: bool) -> Vec<PathBuf> {
    extern "C" fn add(data: *mut c_void, path: *const c_char) {
        if path.is_null() {
            return;
        }
        unsafe {
            let list = &mut *data.cast::<Vec<PathBuf>>();
            if let Ok(p) = CStr::from_ptr(path).to_str() {
                if list.len() <= 64 {
                    list.push(p.into())
                }
            }
        }
    }
    let mut paths = Vec::new();
    unsafe {
        desk_probe(
            x,
            y,
            folder as i32,
            (&mut paths as *mut Vec<PathBuf>).cast(),
            add,
        )
    };
    paths
}

use std::ffi::CString;
use tauri::ipc::Channel;
// Native providers own one Box until all streams/promises have released it.
// File reads run on provider threads, QUIC stays on the async runtime.
struct Export {
    c: Connection,
    source: String,
    sizes: Vec<u64>,
    progress: Channel<V>,
    runtime: tokio::runtime::Handle,
    done: tokio::sync::oneshot::Sender<bool>,
}
#[no_mangle]
unsafe extern "C" fn desk_read(data: *mut c_void, index: i32, offset: u64, buffer: *mut u8) -> i32 {
    let export = &*data.cast::<Export>();
    let Some(&size) = export.sizes.get(index as usize) else {
        return -1;
    };
    let Some(left) = size.checked_sub(offset) else {
        return -1;
    };
    let c = export.c.clone();
    let q = json!({"op":"file","action":"drag_fetch","source":export.source,"index":index,"offset":offset});
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    export.runtime.spawn(async move {
        let _ = tx.send(wire::rpc(&c, q).await);
    });
    let Ok(Ok((m, b))) = rx.recv_timeout(Duration::from_secs(66)) else {
        return -1;
    };
    if b.len() != left.min(transfer::WINDOW as u64) as usize
        || m["digests"] != json!(transfer::digests(&b))
    {
        return -1;
    }
    std::ptr::copy_nonoverlapping(b.as_ptr(), buffer, b.len());
    let _ = export.progress.send(
        json!({"source":export.source,"index":index,"bytes":offset+b.len() as u64,"size":size}),
    );
    b.len() as i32
}
#[no_mangle]
unsafe extern "C" fn desk_end(data: *mut c_void, ok: i32) {
    let export = Box::from_raw(data.cast::<Export>());
    let _ = export.done.send(ok != 0);
}
pub async fn start(window: tauri::Window, c: Connection, q: V, progress: Channel<V>) -> Result<V> {
    let source = s(&q, "source").to_owned();
    let items = q["items"].as_array().context("items")?;
    ensure!(!items.is_empty() && items.len() <= 64);
    let mut names = vec![];
    let mut sizes = vec![];
    for item in items {
        let name = transfer::filename(s(item, "name"))?;
        let size = item["size"].as_u64().context("size")?;
        ensure!(size <= 8 << 30);
        names.push(CString::new(name)?);
        sizes.push(size);
    }
    wire::rpc(
        &c,
        json!({"op":"file","action":"drag_prepare","source":source}),
    )
    .await?;
    let (done, wait) = tokio::sync::oneshot::channel();
    let export = Box::new(Export {
        c: c.clone(),
        source: source.clone(),
        sizes: sizes.clone(),
        progress,
        runtime: tokio::runtime::Handle::current(),
        done,
    });
    let launch = move || {
        let ptrs = names.iter().map(|n| n.as_ptr()).collect::<Vec<_>>();
        unsafe {
            desk_drag(
                Box::into_raw(export).cast(),
                ptrs.len() as i32,
                ptrs.as_ptr(),
                sizes.as_ptr(),
            )
        }
    };
    #[cfg(not(windows))]
    window.run_on_main_thread(launch)?;
    #[cfg(windows)]
    {
        drop(window);
        std::thread::Builder::new()
            .name("file-drag".into())
            .spawn(launch)?;
    }
    let ok = tokio::select! {_=c.closed()=>false,r=wait=>r.unwrap_or(false)};
    let _ = wire::rpc(
        &c,
        json!({"op":"file","action":"drag_cancel","source":source}),
    )
    .await;
    ensure!(ok, "拖出已取消或未获批准");
    Ok(V::Null)
}
#[cfg(test)]
pub(crate) async fn exercise_export(a: &Agent, c: &Connection, path: PathBuf) -> Result<()> {
    let screen = Screen::default();
    screen.update(0, &json!({"token":"test"}), Instant::now());
    let mut refs = References::new(Some(screen.clone()));
    let md = path.metadata()?;
    refs.source = Some((
        Lease {
            screen,
            token: "test".into(),
            id: "files".into(),
            last: Instant::now(),
        },
        vec![Source {
            path,
            size: md.len(),
            modified: md.modified()?,
            file: None,
        }],
        false,
    ));
    let fetch = json!({"action":"drag_fetch","source":"files","offset":0,"index":0});
    assert!(refs.handle(a, c, &fetch).await.is_err());
    refs.handle(a, c, &json!({"action":"drag_prepare","source":"files"}))
        .await?;
    let (header, bytes) = refs.handle(a, c, &fetch).await?;
    assert_eq!(bytes, vec![9; transfer::WINDOW]);
    assert_eq!(header["digests"], json!(transfer::digests(&bytes)));
    let mut tail = fetch.clone();
    tail["offset"] = json!(transfer::WINDOW);
    assert_eq!(refs.handle(a, c, &tail).await?.1, vec![9; 7]);
    refs.handle(a, c, &json!({"action":"drag_cancel","source":"files"}))
        .await?;
    assert!(refs.handle(a, c, &fetch).await.is_err());
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lease_is_bound_to_screen_and_expires() -> Result<()> {
        let screen = Screen::default();
        screen.update(0, &json!({"token":"first"}), Instant::now());
        let mut lease = Lease {
            screen: screen.clone(),
            token: "first".into(),
            id: "folder".into(),
            last: Instant::now(),
        };
        lease.check("folder")?;
        assert!(lease.check("other").is_err());
        lease.last -= Duration::from_secs(91);
        assert!(lease.check("folder").is_err());
        lease.last = Instant::now();
        screen.update(1, &json!({"token":"second"}), Instant::now());
        assert!(lease.check("folder").is_err());
        Ok(())
    }
    #[cfg(unix)]
    #[test]
    fn linked_directory_is_rejected() -> Result<()> {
        let dir = std::env::current_dir()?.join("target");
        let path = dir.join(format!("drag-link-{}", now()));
        std::os::unix::fs::symlink(&dir, &path)?;
        let result = checked(&path);
        std::fs::remove_file(path)?;
        assert!(result.is_err());
        Ok(())
    }
    #[test]
    fn collision_preserves_both() -> Result<()> {
        let dir = PathBuf::from("target").join(format!("drag-{}", now()));
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("文档.txt"), "old")?;
        std::fs::write(dir.join("temp"), "new")?;
        publish(&dir.join("temp"), &dir, "文档.txt")?;
        assert_eq!(std::fs::read(dir.join("文档.txt"))?, b"old");
        assert_eq!(std::fs::read(dir.join("文档 (1).txt"))?, b"new");
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }
    #[test]
    fn absent_reference_never_falls_back() {
        let mut refs = References::new(None);
        assert!(refs.destination(&json!({"targetId":"fake"}), "a").is_err());
        assert!(refs.destination(&json!({}), "a").unwrap().is_none());
        assert!(Screen::default().verify("old").is_err());
    }
}
