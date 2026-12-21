//! Stores the details in sastrakit, per student:
//! - residence, gender and the "prompted" flag as user settings
//!   (`Store::set_setting`), wiped by sign-out along with everything else;
//! - the DOB through `Sastrakit::set_parent_dob`, encrypted in the vault.
//!   sastrakit also uses it to log in to the parent portal as a fallback.

use sastrakit::Sastrakit;

use super::model::{residence_from_key, DetailsInput, Gender, StudentDetails};

const KEY_RESIDENCE: &str = "details.residence";
const KEY_GENDER: &str = "details.gender";
const KEY_DOB_SAVED: &str = "details.dob_saved";
const KEY_PROMPTED: &str = "details.prompted";
const TRUE: &str = "1";

/// Reads the stored details. Residence falls back to what the portal profile
/// says (after the first sync), so it is usually pre-filled.
pub fn load(kit: &Sastrakit) -> Result<StudentDetails, String> {
    let student = kit.student_id().ok_or("Not signed in.")?;
    let store = kit.store();
    let get = |key: &str| {
        store
            .setting(student, key)
            .map_err(|e| format!("Could not read your details: {e}"))
    };
    let residence = match get(KEY_RESIDENCE)?.as_deref().and_then(residence_from_key) {
        Some(r) => Some(r),
        None => kit.profile().ok().flatten().and_then(|p| p.residence),
    };
    Ok(StudentDetails {
        residence,
        gender: get(KEY_GENDER)?.as_deref().and_then(Gender::from_key),
        dob_saved: get(KEY_DOB_SAVED)?.as_deref() == Some(TRUE),
        prompted: get(KEY_PROMPTED)?.as_deref() == Some(TRUE),
    })
}

/// Saves the form. The DOB (if given) goes to the vault first, so a failure
/// there leaves the other answers unchanged too.
pub fn save(kit: &Sastrakit, input: &DetailsInput) -> Result<(), String> {
    let student = kit.student_id().ok_or("Not signed in.")?;
    let err = |e: sastrakit::Error| format!("Could not save your details: {e}");
    if let Some(dob) = input.dob {
        kit.set_parent_dob(dob).map_err(err)?;
    }
    let store = kit.store();
    let set = |key: &str, value: &str| {
        store
            .set_setting(student, key, value)
            .map_err(|e| format!("Could not save your details: {e}"))
    };
    if input.dob.is_some() {
        set(KEY_DOB_SAVED, TRUE)?;
    }
    set(KEY_RESIDENCE, input.residence.as_str())?;
    set(KEY_GENDER, input.gender.key())?;
    set(KEY_PROMPTED, TRUE)?;
    // Residence and gender decide which mess the home-screen widget shows.
    crate::background::refresh_widgets(false);
    Ok(())
}

/// Today's date on this device (for DOB validation).
pub fn today() -> sastrakit::NaiveDate {
    chrono::Local::now().date_naive()
}
