use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

type Job = tokio::task::JoinHandle<Result<(V, Vec<u8>)>>;
type Frame = (quinn::SendStream, V);

#[derive(Default)]
struct Source {
    capture: stream::Capture,
    digest: Option<Vec<u8>>,
}
impl Source {
    fn frame(&mut self, index: u32, q: &V) -> Result<(V, Vec<u8>)> {
        let (mut m, mut bytes) = self.capture.frame(index, q)?;
        // Native unchanged frames skip copying and hashing. The software
        // fallback still needs duplicate suppression on static desktops.
        if !bytes.is_empty() {
            let digest = ring::digest::digest(&ring::digest::SHA256, &bytes);
            if self.digest.as_deref() == Some(digest.as_ref()) && q["cached"] == true {
                m["unchanged"] = json!(true);
                bytes.clear();
            }
            self.digest = Some(digest.as_ref().to_vec());
        }
        Ok((m, bytes))
    }
}

// A running native call cannot be cancelled. Discard its response on reset,
// but keep the slot occupied until it exits, even under repeated screen switches.
pub(super) struct Video {
    source: Arc<Mutex<Source>>,
    pending: Option<Frame>,
    job: Option<Job>,
    reply: Option<quinn::SendStream>,
    sends: Arc<tokio::sync::Semaphore>,
    send_ms: Arc<AtomicU64>,
    pub queue_ms: u128,
}

impl Video {
    pub fn new() -> Self {
        Self {
            source: Default::default(),
            pending: None,
            job: None,
            reply: None,
            sends: Arc::new(tokio::sync::Semaphore::new(2)),
            send_ms: Default::default(),
            queue_ms: 0,
        }
    }
    pub fn reset(&mut self) {
        self.pending = None;
        self.reply = None;
        self.source = Default::default();
    }
    pub async fn request(&mut self, tx: quinn::SendStream, q: V) -> Result<()> {
        if let Some((old, _)) = self.pending.replace((tx, q)) {
            send(old, &json!({"error":"画面请求已替换"}), &[]).await?;
        }
        Ok(())
    }
    pub fn start(&mut self, index: u32, meta: &V) {
        if self.job.is_some() {
            return;
        }
        let Some((tx, mut q)) = self.pending.take() else {
            return;
        };
        let source = self.source.clone();
        q["cached"] = json!(q["cached"] == true && meta.is_object());
        self.reply = Some(tx);
        let started = Instant::now();
        self.job = Some(tokio::task::spawn_blocking(move || {
            let (mut m, b) = source.lock().unwrap().frame(index, &q)?;
            m["captureMs"] = json!(started.elapsed().as_millis());
            Ok((m, b))
        }));
    }
    pub async fn complete(&mut self) -> Result<(V, Vec<u8>)> {
        let Some(job) = self.job.as_mut() else {
            return std::future::pending().await;
        };
        job.await?
    }
    pub async fn publish(
        &mut self,
        done: Result<(V, Vec<u8>)>,
        meta: &mut V,
        age: &mut Instant,
    ) -> Result<()> {
        self.job = None;
        let Some(tx) = self.reply.take() else {
            return Ok(());
        };
        let (mut m, b) = match done {
            Ok(pair) => pair,
            Err(e) => return send(tx, &json!({"error":e.to_string()}), &[]).await,
        };
        let Ok(permit) = self.sends.clone().try_acquire_owned() else {
            return send(tx, &json!({"error":"视频发送忙"}), &[]).await;
        };
        m["queueMs"] = json!(std::mem::take(&mut self.queue_ms));
        m["sendMs"] = json!(self.send_ms.load(Ordering::Relaxed));
        m["token"] = if ["id", "pixels", "width", "height", "x", "y", "scale"]
            .iter()
            .any(|k| meta[*k] != m[*k])
        {
            json!(B64.encode(random()?))
        } else {
            meta["token"].clone()
        };
        *meta = m.clone();
        *age = Instant::now();
        let _ = tx.set_priority(-1);
        let timing = self.send_ms.clone();
        tokio::spawn(async move {
            let _permit = permit;
            let t = Instant::now();
            let _ = send(tx, &m, &b).await;
            timing.store(t.elapsed().as_millis() as u64, Ordering::Relaxed);
        });
        Ok(())
    }
}
