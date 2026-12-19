//! HTTP reachability checks for profile and evidence URLs.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::db::Db;
use crate::error::Result;
use crate::models::Profile;

const USER_AGENT: &str = "ablebase-link-check/1.0";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(12);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct LinkRef {
    pub target: String,
    pub field: String,
    pub url: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LinkStatus {
    Reachable,
    Broken,
    Inconclusive,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LinkCheckItem {
    pub target: String,
    pub field: String,
    pub url: String,
    pub status: LinkStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub http_status: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LinkCheckReport {
    pub ok: bool,
    pub checked: usize,
    pub broken: usize,
    pub inconclusive: usize,
    pub items: Vec<LinkCheckItem>,
}

fn is_http_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    trimmed.starts_with("https://") || trimmed.starts_with("http://")
}

fn push_if_http(out: &mut BTreeSet<LinkRef>, target: &str, field: &str, raw: Option<&str>) {
    if let Some(url) = raw.map(str::trim).filter(|u| is_http_url(u)) {
        out.insert(LinkRef {
            target: target.to_string(),
            field: field.to_string(),
            url: url.to_string(),
        });
    }
}

fn collect_profile_urls(profile: &Profile, out: &mut BTreeSet<LinkRef>) {
    match &profile.links {
        Value::Object(map) => {
            for (k, v) in map {
                push_if_http(out, "profile", &format!("links.{k}"), v.as_str());
            }
        }
        Value::Array(arr) => {
            for (i, v) in arr.iter().enumerate() {
                push_if_http(out, "profile", &format!("links[{i}]"), v.as_str());
            }
        }
        _ => {}
    }
}

pub fn collect_library_urls(db: &Db, include_excluded: bool) -> Result<Vec<LinkRef>> {
    let mut out = BTreeSet::new();
    if let Ok(profile) = db.get_profile() {
        collect_profile_urls(&profile, &mut out);
    }
    for p in db.list_projects()? {
        if p.exclude && !include_excluded {
            continue;
        }
        push_if_http(&mut out, &p.id, "github", p.github.as_deref());
        push_if_http(&mut out, &p.id, "url", p.url.as_deref());
    }
    for c in db.list_certifications()? {
        if c.exclude && !include_excluded {
            continue;
        }
        push_if_http(&mut out, &c.id, "url", c.url.as_deref());
    }
    for p in db.list_publications()? {
        if p.exclude && !include_excluded {
            continue;
        }
        push_if_http(&mut out, &p.id, "url", p.url.as_deref());
    }
    Ok(out.into_iter().collect())
}

pub fn collect_selection_urls(db: &Db, selection_id: &str) -> Result<Vec<LinkRef>> {
    let sel = db.get_selection(selection_id)?;
    let mut out = BTreeSet::new();
    if let Ok(profile) = db.get_profile() {
        collect_profile_urls(&profile, &mut out);
    }
    // Templates print links on individual entry placements only. A standalone
    // bullet or grouped row does not print the parent entry's URLs.
    if let Some(outline) = &sel.presentation.outline {
        let records: HashMap<_, _> = db
            .records()?
            .into_iter()
            .filter(|r| r.visible(&sel.presentation))
            .map(|r| (r.id.clone(), r))
            .collect();
        for section in outline.sections.iter().filter(|s| !s.hidden) {
            for place in &section.placements {
                let Some(entry) = records.get(&place.source) else {
                    continue;
                };
                if entry.grouped(section.arrangement_for(place), place) {
                    continue;
                }
                for (field, url) in entry.display_links() {
                    push_if_http(&mut out, &place.source, field, Some(url));
                }
            }
        }
        return Ok(out.into_iter().collect());
    }
    let hidden: HashSet<&str> = sel.presentation.hidden.iter().map(String::as_str).collect();
    let mut active_entities: HashSet<String> = sel
        .included
        .entities
        .iter()
        .filter(|id| !hidden.contains(id.as_str()))
        .cloned()
        .collect();
    for bref in &sel.included.bullets {
        if hidden.contains(bref.as_str()) {
            continue;
        }
        if let Some(eid) = crate::BulletRef::entity_id_of(bref) {
            if !hidden.contains(eid) {
                active_entities.insert(eid.to_string());
            }
        }
    }

    for eid in active_entities {
        if crate::EntityKind::Project.id_matches(&eid) {
            if let Ok(p) = db.get_project(&eid) {
                if !p.exclude {
                    push_if_http(&mut out, &p.id, "github", p.github.as_deref());
                    push_if_http(&mut out, &p.id, "url", p.url.as_deref());
                }
            }
        } else if crate::EntityKind::Publication.id_matches(&eid) {
            if let Ok(p) = db.get_publication(&eid) {
                if !p.exclude {
                    push_if_http(&mut out, &p.id, "url", p.url.as_deref());
                }
            }
        }
    }
    Ok(out.into_iter().collect())
}

fn build_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(REQUEST_TIMEOUT))
        .user_agent(USER_AGENT)
        .build()
        .into()
}

fn probe_with_agent(agent: &ureq::Agent, url: &str) -> (LinkStatus, Option<u16>, Option<String>) {
    let head = agent.head(url).call();
    let code = match head {
        Ok(resp) => resp.status().as_u16(),
        Err(e) => return (LinkStatus::Broken, None, Some(e.to_string())),
    };
    let final_code =
        if code == 405 || code == 403 || ((400..500).contains(&code) && code != 404 && code != 410)
        {
            match agent.get(url).call() {
                Ok(resp) => resp.status().as_u16(),
                Err(e) => return (LinkStatus::Broken, None, Some(e.to_string())),
            }
        } else {
            code
        };
    let status = if (200..400).contains(&final_code) {
        LinkStatus::Reachable
    } else if final_code == 404 || final_code == 410 {
        LinkStatus::Broken
    } else {
        LinkStatus::Inconclusive
    };
    (status, Some(final_code), None)
}

pub fn check_links(
    db: &Db,
    selection_id: Option<&str>,
    include_excluded: bool,
    strict: bool,
) -> Result<LinkCheckReport> {
    let refs = match selection_id {
        Some(sid) => collect_selection_urls(db, sid)?,
        None => collect_library_urls(db, include_excluded)?,
    };
    let agent = build_agent();
    let mut cache: HashMap<String, (LinkStatus, Option<u16>, Option<String>)> = HashMap::new();
    let mut items = Vec::with_capacity(refs.len());
    let mut broken = 0usize;
    let mut inconclusive = 0usize;

    for link in refs {
        let (status, http_status, detail) = cache
            .entry(link.url.clone())
            .or_insert_with(|| probe_with_agent(&agent, &link.url))
            .clone();
        match status {
            LinkStatus::Reachable => {}
            LinkStatus::Broken => broken += 1,
            LinkStatus::Inconclusive => inconclusive += 1,
        }
        items.push(LinkCheckItem {
            target: link.target,
            field: link.field,
            url: link.url,
            status,
            http_status,
            detail,
        });
    }

    let ok = broken == 0 && (!strict || inconclusive == 0);
    Ok(LinkCheckReport {
        ok,
        checked: items.len(),
        broken,
        inconclusive,
        items,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Included, Job, PresentationOverrides, Project, Selection};
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    fn spawn_test_server(expected_requests: usize) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        thread::spawn(move || {
            for _ in 0..expected_requests {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut buf = [0u8; 1024];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let first_line = req.lines().next().unwrap_or("");
                let mut parts = first_line.split_whitespace();
                let method = parts.next().unwrap_or("GET");
                let path = parts.next().unwrap_or("/");
                let status_line = match (method, path) {
                    (_, "/ok") => "HTTP/1.1 200 OK",
                    ("HEAD", "/head-405") => "HTTP/1.1 405 Method Not Allowed",
                    ("GET", "/head-405") => "HTTP/1.1 200 OK",
                    (_, "/missing") => "HTTP/1.1 404 Not Found",
                    (_, "/blocked") => "HTTP/1.1 403 Forbidden",
                    _ => "HTTP/1.1 404 Not Found",
                };
                let resp =
                    format!("{status_line}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                let _ = stream.write_all(resp.as_bytes());
            }
        });
        format!("http://{addr}")
    }

    #[test]
    fn check_links_probes_selection_urls_and_handles_head_fallback() {
        // /ok (HEAD), /head-405 (HEAD + GET), /missing (HEAD), /blocked (HEAD + GET) = 6 requests
        let base = spawn_test_server(6);
        let db = Db::open_in_memory().unwrap();
        db.upsert_profile(Profile {
            id: "profile".into(),
            full_name: "Link Tester".into(),
            headline: None,
            email: None,
            phone: None,
            location: None,
            links: serde_json::json!({
                "website": format!("{base}/ok"),
                "linkedin": format!("{base}/blocked"),
            }),
            summary: None,
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_project(Project {
            id: "projects/good".into(),
            name: "Good".into(),
            project_type: None,
            status: None,
            date: None,
            url: Some(format!("{base}/head-405")),
            github: Some(format!("{base}/missing")),
            notes: None,
            keywords: vec![],
            tags: vec![],
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_project(Project {
            id: "projects/unselected".into(),
            name: "Unselected".into(),
            project_type: None,
            status: None,
            date: None,
            url: Some(format!("{base}/unused-404")),
            github: None,
            notes: None,
            keywords: vec![],
            tags: vec![],
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_job(Job {
            id: "job/links".into(),
            title: None,
            company: None,
            source_url: None,
            jd_text: String::new(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_selection(Selection {
            id: "selection/links".into(),
            job_id: "job/links".into(),
            label: None,
            page_target: 1.0,
            included: Included {
                section_order: vec![],
                entities: vec!["projects/good".into()],
                bullets: vec![],
                skills: vec![],
            },
            score_snapshot: None,
            presentation: PresentationOverrides::default(),
            created_at: String::new(),
            updated_at: String::new(),
            confirmed_skills: None,
        })
        .unwrap();

        let report = check_links(&db, Some("selection/links"), false, false).unwrap();
        assert_eq!(report.checked, 4);
        assert_eq!(report.broken, 1);
        assert_eq!(report.inconclusive, 1);
        assert!(!report.ok);
        assert!(report
            .items
            .iter()
            .any(|i| i.field == "url" && i.status == LinkStatus::Reachable));
        assert!(report
            .items
            .iter()
            .any(|i| i.field == "github" && i.status == LinkStatus::Broken));
        assert!(report
            .items
            .iter()
            .any(|i| i.field == "links.linkedin" && i.status == LinkStatus::Inconclusive));
    }
}
