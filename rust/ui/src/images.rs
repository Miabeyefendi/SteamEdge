//! Pictures from Steam's CDN: fetched once, kept on disk, decoded by gpui.

use std::future::Future;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, OnceLock};
use std::time::Duration;

use gpui::{App, Asset, Image, ImageFormat, ImageSource, Img, ObjectFit, SharedString, img, prelude::*};

const CDN: &str = "https://cdn.cloudflare.steamstatic.com/steam/apps/";
const LARGEST: usize = 4 << 20;

static FOLDER: OnceLock<PathBuf> = OnceLock::new();
// Through the relay of the engine, so pictures leave by the proxy of the account on screen like everything else it does.
// No connection is kept: one made before an account switch would keep the old way out.
static HTTP: LazyLock<Option<reqwest::Client>> = LazyLock::new(|| {
    let mut client = reqwest::Client::builder().timeout(Duration::from_secs(20)).pool_max_idle_per_host(0);
    if let Some(port) = crate::proxy::port() {
        client = client.proxy(reqwest::Proxy::all(format!("http://127.0.0.1:{port}")).ok()?);
    }
    client.build().ok()
});

pub fn keep_in(folder: PathBuf) {
    let _ = std::fs::create_dir_all(&folder);
    let _ = FOLDER.set(folder);
}

/// The pictures on disk are fetched again when they are needed.
pub fn forget_files() {
    for file in FOLDER.get().and_then(|f| std::fs::read_dir(f).ok()).into_iter().flatten().flatten() {
        let _ = std::fs::remove_file(file.path());
    }
}

fn format_of(bytes: &[u8]) -> Option<ImageFormat> {
    match bytes {
        [0xFF, 0xD8, ..] => Some(ImageFormat::Jpeg),
        [0x89, b'P', b'N', b'G', ..] => Some(ImageFormat::Png),
        [b'G', b'I', b'F', ..] => Some(ImageFormat::Gif),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some(ImageFormat::Webp),
        _ => None,
    }
}

async fn fetch(url: String) -> Option<Vec<u8>> {
    let mut name = DefaultHasher::new();
    url.hash(&mut name);
    let file = FOLDER.get().map(|f| f.join(format!("{:016x}", name.finish())));
    if let Some(file) = &file
        && let Ok(bytes) = tokio::fs::read(file).await
    {
        return Some(bytes);
    }
    let reply = HTTP.as_ref()?.get(&url).send().await.ok()?.error_for_status().ok()?;
    let bytes = reply.bytes().await.ok()?;
    if bytes.len() > LARGEST || format_of(&bytes).is_none() {
        return None;
    }
    if let Some(file) = &file {
        let _ = tokio::fs::write(file, &bytes).await;
    }
    Some(bytes.to_vec())
}

struct Remote;

impl Asset for Remote {
    type Source = SharedString;
    type Output = Option<Arc<Image>>;

    fn load(url: SharedString, _: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        // the request needs the tokio runtime; gpui waits for it on its own threads
        let task = crate::async_runtime::spawn(fetch(url.to_string()));
        async move {
            let bytes = task.await.ok()??;
            Some(Arc::new(Image::from_bytes(format_of(&bytes)?, bytes)))
        }
    }
}

/// The first of the addresses that answers with a picture; nothing is drawn until then.
pub fn picture(urls: Vec<String>) -> Img {
    let urls: Vec<SharedString> = urls.into_iter().filter(|u| u.starts_with("https://")).map(SharedString::from).collect();
    img(ImageSource::Custom(Arc::new(move |window, cx| {
        for url in &urls {
            if let Some(image) = window.use_asset::<Remote>(url, cx)? {
                return image.use_render_image(window, cx).map(Ok);
            }
        }
        None
    })))
    .object_fit(ObjectFit::Cover)
}

/// The cover of a game (2.14:1); games without one have the capsule.
pub fn game(app_id: u64) -> Img {
    picture(vec![format!("{CDN}{app_id}/header.jpg"), format!("{CDN}{app_id}/capsule_616x353.jpg")])
}
