//! Demo mode (`KUBUNO_DEMO_MODE=1`, set by the core on a public demo instance).
//!
//! The wiki module never contacts a third party (links and templates resolve
//! against the local index only), so nothing has to be refused here. What the
//! demo adds is a small fictional wiki for every user, created the first time
//! the user opens the module, so the module is not empty. Sample content only
//! uses reserved example domains.

use axum::{
    extract::{Request, State},
    http::Method,
    middleware::Next,
    response::Response,
};
use uuid::Uuid;

use crate::{
    middleware::WikiUser,
    models::{page::SavePageRequest, wiki::CreateWikiRequest},
    services::{page_service, wiki_service},
    state::AppState,
};

/// Name of the sample wiki.
pub const DEMO_WIKI_NAME: &str = "Demo wiki";

/// `(title, content)` of every sample page, written in the wiki markup.
pub const DEMO_PAGES: &[(&str, &str)] = &[
    (
        "Welcome",
        "== Welcome ==\n\
         This is a '''fictional''' wiki created for the demo. Edit anything you like.\n\n\
         * [[Getting started]]\n\
         * [[Meeting notes]]\n\
         * [[Team handbook]]\n\n\
         Questions? Write to the team at team@example.com.\n\n\
         [[Category:Demo]]",
    ),
    (
        "Getting started",
        "== Getting started ==\n\
         # Create a page by following a red link, or use the '''New page''' button.\n\
         # Link pages together with double brackets, for example [[Welcome]].\n\
         # Group pages with a category tag at the bottom.\n\n\
         Every change is kept in the page history.\n\n\
         [[Category:Demo]]\n[[Category:Guides]]",
    ),
    (
        "Meeting notes",
        "== Weekly meeting ==\n\
         '''Attendees:''' Julien, Marion\n\n\
         === Decisions ===\n\
         * Ship the sample release on Friday.\n\
         * Review the [[Team handbook]] next week.\n\n\
         === Actions ===\n\
         * Marion: update the roadmap.\n\
         * Julien: write the announcement.\n\n\
         [[Category:Demo]]",
    ),
    (
        "Team handbook",
        "== Team handbook ==\n\
         Working hours, tools and habits of the fictional Example team.\n\n\
         === Contact ===\n\
         Public site: https://www.example.org\n\n\
         See also [[Welcome]].\n\n\
         [[Category:Guides]]",
    ),
];

/// Deterministic id of a user's sample wiki, derived from the user id: two
/// concurrent first accesses collide on the primary key, so only one wins.
fn demo_wiki_id(user_id: Uuid) -> Uuid {
    Uuid::from_u128(user_id.as_u128() ^ 0x6b75_6275_6e6f_2d64_656d_6f2d_7769_6b69)
}

/// Layer seeding the sample wiki when a user lists their wikis. A no-op unless
/// the demo flag is set; a failure is logged and never blocks the request.
pub async fn demo_seed(State(state): State<AppState>, req: Request, next: Next) -> Response {
    if state.settings.demo_mode && req.method() == Method::GET && req.uri().path() == "/wikis" {
        if let Some(user) = req.extensions().get::<WikiUser>().cloned() {
            if let Err(e) = ensure_demo_wiki(&state, &user).await {
                tracing::error!(error = %e, user_id = %user.id, "Demo wiki could not be prepared");
            }
        }
    }
    next.run(req).await
}

/// Creates the sample wiki unless the user already has at least one wiki.
/// Idempotent and safe under concurrent calls.
pub async fn ensure_demo_wiki(state: &AppState, user: &WikiUser) -> Result<(), crate::errors::WikiError> {
    let existing = wiki_service::list_wikis(state, user.id).await?;
    if !existing.is_empty() {
        return Ok(());
    }
    let wiki = match wiki_service::create_wiki(
        state,
        user.id,
        CreateWikiRequest {
            id: Some(demo_wiki_id(user.id)),
            name: DEMO_WIKI_NAME.to_string(),
            description: "A fictional wiki with a few sample pages.".to_string(),
            is_shared: false,
        },
    )
    .await
    {
        Ok(w) => w,
        // A concurrent request created it first: nothing left to do.
        Err(e) => {
            tracing::debug!(error = %e, "Demo wiki creation skipped");
            return Ok(());
        }
    };
    let author = if user.display_name.is_empty() { user.email.clone() } else { user.display_name.clone() };
    for (title, content) in DEMO_PAGES {
        let req = SavePageRequest {
            id: None,
            namespace: None,
            title: (*title).to_string(),
            content: (*content).to_string(),
            comment: "Sample page".to_string(),
            minor: false,
        };
        if let Err(e) = page_service::save_page(state, &wiki, user.id, &author, req).await {
            tracing::error!(error = %e, page = %title, "Demo page could not be saved");
        }
    }
    tracing::info!(user_id = %user.id, "Demo wiki created");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wiki_ids_are_stable_and_distinct() {
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        assert_eq!(demo_wiki_id(a), demo_wiki_id(a));
        assert_ne!(demo_wiki_id(a), demo_wiki_id(b));
        assert_ne!(demo_wiki_id(a), a);
    }

    #[test]
    fn sample_pages_are_fictional() {
        let mut titles = std::collections::HashSet::new();
        for (title, content) in DEMO_PAGES {
            assert!(titles.insert(*title), "duplicate title {title}");
            for token in content.split_whitespace().filter(|t| t.contains("://") || t.contains('@')) {
                assert!(token.contains("example."), "non-example address: {token}");
            }
        }
    }
}
