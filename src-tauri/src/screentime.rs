// [Astra 2026-11-29]

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    path::PathBuf,
};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenTimeDay {
    pub date: NaiveDate,
    pub total_sec: u64,
    pub idle_excluded: bool,
    pub hours: [u64; 24],
    pub apps: Vec<AppUsage>,
    pub sites: Vec<SiteUsage>,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct AppUsage {
    pub exe: String,
    pub name: String,
    pub icon: Option<String>,
    pub sec: u64,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SiteUsage {
    pub domain: String,
    pub sec: u64,
    pub blocked: bool,
}

fn normalized_domain(domain: &str) -> String {
    let domain = domain.trim().trim_end_matches('.').to_ascii_lowercase();
    domain
        .strip_prefix("www.")
        .filter(|rest| rest.contains('.'))
        .unwrap_or(&domain)
        .to_owned()
}

fn redact(day: &mut ScreenTimeDay, blocked: &HashSet<String>) {
    day.sites.retain(|site| {
        !site.blocked
            && crate::guard_watch::match_domain(&normalized_domain(&site.domain), blocked).is_none()
    });
}

pub struct Store {
    dir: PathBuf,
    blocked: HashSet<String>,
    migrated: bool,
    dirty: BTreeMap<NaiveDate, ScreenTimeDay>,
}
impl Store {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            blocked: HashSet::new(),
            migrated: false,
            dirty: BTreeMap::new(),
        }
    }

    pub fn set_blocked(&mut self, domains: HashSet<String>) -> Result<(), String> {
        let blocked = domains.iter().map(|d| normalized_domain(d)).collect();
        if self.migrated && self.blocked == blocked {
            return Ok(());
        }
        self.blocked = blocked;
        self.migrated = false;
        for day in self.dirty.values_mut() {
            redact(day, &self.blocked);
        }
        let entries = match std::fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                self.migrated = true;
                return Ok(());
            }
            Err(err) => return Err(err.to_string()),
        };
        for entry in entries {
            let path = entry.map_err(|err| err.to_string())?.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json")
                || !path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .is_some_and(|stem| stem.parse::<NaiveDate>().is_ok())
            {
                continue;
            }
            let bytes = std::fs::read(&path).map_err(|err| err.to_string())?;
            let Ok(mut day) = serde_json::from_slice::<ScreenTimeDay>(&bytes) else {
                continue;
            };
            let before = day.sites.len();
            redact(&mut day, &self.blocked);
            if day.sites.len() != before {
                let clean = serde_json::to_vec(&day).map_err(|err| err.to_string())?;
                crate::guard::write_atomic(&path, &clean)?;
            }
        }
        self.migrated = true;
        Ok(())
    }

    fn load(&self, date: NaiveDate) -> Result<ScreenTimeDay, String> {
        let path = self.dir.join(format!("{date}.json"));
        match std::fs::read(path) {
            Ok(data) => {
                let mut day = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
                redact(&mut day, &self.blocked);
                Ok(day)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(ScreenTimeDay {
                date,
                total_sec: 0,
                idle_excluded: true,
                hours: [0; 24],
                apps: Vec::new(),
                sites: Vec::new(),
            }),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn record(
        &mut self,
        date: NaiveDate,
        hour: usize,
        exe: &str,
        site: Option<&str>,
        idle_ms: u64,
        interactive: bool,
    ) -> Result<(), String> {
        if !interactive || idle_ms > 120_000 || exe.is_empty() || hour >= 24 {
            return Ok(());
        }
        let site = site.map(normalized_domain);
        if site
            .as_ref()
            .is_some_and(|domain| crate::guard_watch::match_domain(domain, &self.blocked).is_some())
        {
            return Ok(());
        }
        if !self.dirty.contains_key(&date) {
            let day = self.load(date)?;
            self.dirty.insert(date, day);
        }
        let day = self.dirty.get_mut(&date).expect("hari baru dimuat");
        day.total_sec += 1;
        day.hours[hour] += 1;
        if let Some(app) = day.apps.iter_mut().find(|row| row.exe == exe) {
            app.sec += 1
        } else {
            day.apps.push(AppUsage {
                exe: exe.into(),
                name: exe.trim_end_matches(".exe").into(),
                icon: None,
                sec: 1,
            });
        }
        if let Some(domain) = site {
            if let Some(row) = day.sites.iter_mut().find(|row| row.domain == domain) {
                row.sec += 1;
            } else {
                day.sites.push(SiteUsage {
                    domain,
                    sec: 1,
                    blocked: false,
                })
            }
        }
        Ok(())
    }

    pub fn days(&self, date: NaiveDate, days: u8) -> Result<Vec<ScreenTimeDay>, String> {
        if !(1..=7).contains(&days) {
            return Err("days harus 1 sampai 7".into());
        }
        (0..days)
            .map(|offset| {
                let date = date
                    .checked_sub_days(chrono::Days::new(offset.into()))
                    .ok_or("Tanggal di luar jangkauan")?;
                let mut day = match self.dirty.get(&date) {
                    Some(v) => v.clone(),
                    None => self.load(date)?,
                };
                redact(&mut day, &self.blocked);
                day.apps
                    .sort_by(|a, b| b.sec.cmp(&a.sec).then(a.exe.cmp(&b.exe)));
                day.sites
                    .sort_by(|a, b| b.sec.cmp(&a.sec).then(a.domain.cmp(&b.domain)));
                Ok(day)
            })
            .collect()
    }

    pub fn flush(&mut self) -> Result<(), String> {
        for (date, day) in &self.dirty {
            let bytes = serde_json::to_vec(day).map_err(|e| e.to_string())?;
            crate::guard::write_atomic(&self.dir.join(format!("{date}.json")), &bytes)?;
        }
        self.dirty.clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migrates_old_rows_and_drops_the_entire_blocked_sample() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let mut store = Store::new(dir.clone());
        let date = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        for host in ["m.example.org", "notexample.org", "old.example.net"] {
            store
                .record(date, 9, "browser.exe", Some(host), 0, true)
                .unwrap();
        }
        store.dirty.get_mut(&date).unwrap().sites[2].blocked = true;
        store.flush().unwrap();
        assert_eq!(store.days(date, 1).unwrap()[0].sites.len(), 2);
        store
            .set_blocked(HashSet::from(["WWW.EXAMPLE.ORG".into()]))
            .unwrap();
        store
            .record(
                date,
                9,
                "browser.exe",
                Some("WWW.NEWS.Example.Org."),
                0,
                true,
            )
            .unwrap();
        store.flush().unwrap();
        let saved: ScreenTimeDay =
            serde_json::from_slice(&std::fs::read(dir.join(format!("{date}.json"))).unwrap())
                .unwrap();
        assert_eq!(saved.sites.len(), 1);
        assert_eq!(saved.sites[0].domain, "notexample.org");
        assert_eq!(
            (saved.total_sec, saved.hours[9], saved.apps[0].sec),
            (3, 3, 3)
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn separates_midnight_excludes_idle_and_restores_sorted_usage() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let mut store = Store::new(dir.clone());
        let first = NaiveDate::from_ymd_opt(2026, 11, 29).unwrap();
        let next = first.succ_opt().unwrap();
        store
            .record(first, 23, "browser.exe", Some("example.org"), 120000, true)
            .unwrap();
        store
            .record(first, 23, "reader.exe", None, 120001, true)
            .unwrap();
        store.record(next, 0, "editor.exe", None, 0, true).unwrap();
        store
            .record(next, 1, "browser.exe", Some("example.org"), 0, true)
            .unwrap();
        store
            .record(next, 1, "browser.exe", Some("example.org"), 0, true)
            .unwrap();
        store.record(next, 2, "locked.exe", None, 0, false).unwrap();
        let days = store.days(next, 2).unwrap();
        assert_eq!(days[0].hours[2], 0);
        assert_eq!(days.len(), 2);
        assert_eq!(
            (days[0].date, days[0].total_sec, days[0].hours[1]),
            (next, 3, 2)
        );
        assert_eq!(
            (&*days[0].apps[0].exe, days[0].apps[0].sec),
            ("browser.exe", 2)
        );
        assert_eq!(
            (
                days[1].total_sec,
                days[1].sites[0].blocked,
                days[1].hours[23]
            ),
            (1, false, 1)
        );
        store.flush().unwrap();
        let mut loaded = Store::new(dir.clone());
        assert_eq!(loaded.days(next, 2).unwrap(), days);
        loaded.record(next, 2, "editor.exe", None, 0, true).unwrap();
        assert_eq!(loaded.days(next, 1).unwrap()[0].total_sec, 4);
        assert!(loaded.days(next, 8).is_err());
        assert!(loaded.days(next, 0).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
