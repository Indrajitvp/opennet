//! Virtual ID card: the portal's printable card
//! (`academy/report/PrintVirtualIDCard.jsp`, via sastrakit's
//! `virtual_id_card`), shown on the Profile screen.
//!
//! sastrakit does not store the card, so the app keeps one copy per student
//! in its private data folder (`id_card/virtual-id-<student id>.pdf`): the
//! card then opens offline, e.g. at the gate. It is downloaded the first time
//! Profile opens and again on "Refresh". A failed download keeps the saved
//! copy.

use std::path::PathBuf;

use sastrakit::{PortalError, Sastrakit};

fn path(kit: &Sastrakit) -> Option<PathBuf> {
    let student = kit.student_id()?;
    Some(
        crate::ui::theme::prefs::data_dir()?
            .join("id_card")
            .join(format!("virtual-id-{}.pdf", student.0)),
    )
}

/// The saved card of the signed-in student and when it was saved (unix
/// seconds), if any.
pub fn saved(kit: &Sastrakit) -> Option<(PathBuf, i64)> {
    let path = path(kit)?;
    let modified = std::fs::metadata(&path).ok()?.modified().ok()?;
    let at = modified
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
    Some((path, at))
}

/// Downloads the card and saves it (replacing the old copy only once the new
/// one is fully written). Returns the file's path.
pub async fn download(kit: &Sastrakit) -> Result<PathBuf, String> {
    let path = path(kit).ok_or("Sign in to download your ID card.")?;
    let card = kit.virtual_id_card().await.map_err(|e| message(&e))?;
    let write = || -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("pdf.part");
        std::fs::write(&tmp, &card.content)?;
        std::fs::rename(&tmp, &path)
    };
    write().map_err(|e| format!("Couldn't save the ID card: {e}"))?;
    Ok(path)
}

/// Text for a failed download.
fn message(e: &sastrakit::Error) -> String {
    match e {
        sastrakit::Error::NotLoggedIn
        | sastrakit::Error::Portal(
            PortalError::AuthenticationRequired
            | PortalError::InvalidCredentials
            | PortalError::SessionExpired,
        ) => "Sign in to the portal again to download your ID card.".into(),
        sastrakit::Error::Portal(PortalError::LayoutChanged { .. } | PortalError::Parse { .. }) => {
            "The portal didn't send an ID card. Try again later.".into()
        }
        sastrakit::Error::Portal(p) if p.is_transient() => {
            "Couldn't reach the portal. Check your connection and try again.".into()
        }
        other => other.to_string(),
    }
}
