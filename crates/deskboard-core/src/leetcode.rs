use chrono::{DateTime, Local, Utc};
use serde::{Deserialize, Serialize};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::sync::mpsc::Sender;
use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::Networking::WinHttp::{
    WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen,
    WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData,
    WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts, INTERNET_DEFAULT_HTTPS_PORT,
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ADDREQ_FLAG_ADD, WINHTTP_ADDREQ_FLAG_REPLACE,
    WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};
use windows::Win32::UI::WindowsAndMessaging::{IsWindow, PostMessageW, WM_APP};
use windows::Win32::Foundation::{LPARAM, WPARAM};

pub const WM_LEETCODE_EVENT: u32 = WM_APP + 104;
pub const LEETCODE_CACHE_TTL_SECS: i64 = 15 * 60;

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DailyStatus {
    Solved,
    NotSolved,
    UncertainRecentLimit,
    NoUsername,
    #[default]
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DailyChallenge {
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub title_slug: String,
    #[serde(default)]
    pub difficulty: Option<String>,
    #[serde(default)]
    pub link: String,
    #[serde(default)]
    pub status: DailyStatus,
    #[serde(default)]
    pub completed_date: Option<String>,
}

impl DailyChallenge {
    pub fn full_url(&self) -> String {
        if self.link.starts_with("http://") || self.link.starts_with("https://") {
            self.link.clone()
        } else if self.link.starts_with('/') {
            format!("https://leetcode.com{}", self.link)
        } else if !self.title_slug.is_empty() {
            format!("https://leetcode.com/problems/{}/", self.title_slug)
        } else {
            "https://leetcode.com/problemset/".to_string()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ProblemStats {
    #[serde(default)]
    pub total_solved: Option<u32>,
    #[serde(default)]
    pub easy_solved: Option<u32>,
    #[serde(default)]
    pub medium_solved: Option<u32>,
    #[serde(default)]
    pub hard_solved: Option<u32>,
    #[serde(default)]
    pub total_submissions: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RatingPoint {
    #[serde(default)]
    pub rating: f32,
    #[serde(default)]
    pub start_time: i64,
    #[serde(default)]
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ContestStats {
    #[serde(default)]
    pub rating: Option<f32>,
    #[serde(default)]
    pub global_ranking: Option<u32>,
    #[serde(default)]
    pub attended_count: Option<u32>,
    #[serde(default)]
    pub history: Vec<RatingPoint>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct LeetCodeSnapshot {
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub fetched_at_ts: i64,
    #[serde(default)]
    pub daily: Option<DailyChallenge>,
    #[serde(default)]
    pub problems: Option<ProblemStats>,
    #[serde(default)]
    pub contest: Option<ContestStats>,
    #[serde(default)]
    pub recent_titles: Vec<String>,
    #[serde(default)]
    pub last_error: Option<String>,
}

impl LeetCodeSnapshot {
    pub fn is_stale(&self, now_ts: i64, configured_username: &str) -> bool {
        let cur = normalize_username(configured_username);
        let cached = normalize_username(&self.username);
        if !cached.eq_ignore_ascii_case(&cur) {
            return true;
        }
        if self.fetched_at_ts <= 0 || now_ts < self.fetched_at_ts {
            return true;
        }
        if now_ts - self.fetched_at_ts >= LEETCODE_CACHE_TTL_SECS {
            return true;
        }
        if let Some(daily) = &self.daily {
            let today_utc = DateTime::<Utc>::from_timestamp(now_ts, 0)
                .unwrap_or_else(Utc::now)
                .format("%Y-%m-%d")
                .to_string();
            if !daily.date.is_empty() && daily.date != today_utc {
                return true;
            }
        }
        false
    }
}

#[derive(Debug, Clone)]
pub struct LeetCodeFetchEvent {
    pub request_username: String,
    pub snapshot: Option<LeetCodeSnapshot>,
    pub error: Option<String>,
}

struct InternetHandle(*mut std::ffi::c_void);

impl Drop for InternetHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn strip_prefix_ascii_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    if s.len() >= prefix.len() && s[..prefix.len()].eq_ignore_ascii_case(prefix) {
        Some(&s[prefix.len()..])
    } else {
        None
    }
}

pub fn normalize_username(raw: &str) -> String {
    let mut s = raw.trim();
    if let Some(rest) = strip_prefix_ascii_ci(s, "https://")
        .or_else(|| strip_prefix_ascii_ci(s, "http://"))
    {
        s = rest;
    }
    if let Some(rest) = strip_prefix_ascii_ci(s, "www.") {
        s = rest;
    }
    if let Some(rest) = strip_prefix_ascii_ci(s, "leetcode.com/u/") {
        s = rest;
    } else if let Some(rest) = strip_prefix_ascii_ci(s, "leetcode.com/") {
        s = rest;
    }
    s = s.trim_start_matches('@').trim_matches('/');
    if let Some((first, _)) = s.split_once(['/', '?', '#']) {
        s = first;
    }
    s.trim().to_string()
}

pub fn spawn_fetch(
    username: String,
    board_hwnd: HWND,
    tx: Sender<LeetCodeFetchEvent>,
) {
    let hwnd_raw = board_hwnd.0 as isize;
    std::thread::spawn(move || {
        let trimmed = normalize_username(&username);
        let event = match fetch_leetcode_data(&trimmed) {
            Ok(snapshot) => LeetCodeFetchEvent {
                request_username: trimmed,
                snapshot: Some(snapshot),
                error: None,
            },
            Err(err) => LeetCodeFetchEvent {
                request_username: trimmed,
                snapshot: None,
                error: Some(err),
            },
        };
        let _ = tx.send(event);
        if hwnd_raw != 0 {
            unsafe {
                let target = HWND(hwnd_raw as *mut _);
                if IsWindow(target).as_bool() {
                    let _ = PostMessageW(target, WM_LEETCODE_EVENT, WPARAM(0), LPARAM(0));
                }
            }
        }
    });
}

fn build_graphql_payload(username: &str) -> String {
    if username.is_empty() {
        let query = r#"
query DailyChallengeOnly {
  activeDailyCodingChallengeQuestion {
    date
    link
    question {
      title
      titleSlug
      difficulty
    }
  }
}
"#;
        serde_json::json!({
            "query": query,
            "variables": {}
        })
        .to_string()
    } else {
        let query = r#"
query DeskBoardLeetCode($username: String!, $limit: Int!) {
  activeDailyCodingChallengeQuestion {
    date
    link
    question {
      title
      titleSlug
      difficulty
    }
  }
  matchedUser(username: $username) {
    username
    submitStats: submitStatsGlobal {
      acSubmissionNum {
        difficulty
        count
        submissions
      }
      totalSubmissionNum {
        difficulty
        count
        submissions
      }
    }
  }
  recentAcSubmissionList(username: $username, limit: $limit) {
    id
    title
    titleSlug
    timestamp
  }
  userContestRanking(username: $username) {
    attendedContestsCount
    rating
    globalRanking
  }
  userContestRankingHistory(username: $username) {
    attended
    rating
    ranking
    contest {
      title
      startTime
    }
  }
}
"#;
        serde_json::json!({
            "query": query,
            "variables": {
                "username": username,
                "limit": 20
            }
        })
        .to_string()
    }
}

fn post_graphql(payload: &str) -> Result<String, String> {
    unsafe {
        let ua = wide("Mozilla/5.0 (Windows NT 10.0; Win64; x64) DeskBoard/1.0");
        let session = WinHttpOpen(
            PCWSTR(ua.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if session.is_null() {
            return Err(format!(
                "WinHttpOpen failed ({:?})",
                windows::core::Error::from_win32()
            ));
        }
        let _session_guard = InternetHandle(session);
        let _ = WinHttpSetTimeouts(session, 5000, 8000, 8000, 12000);

        let host = wide("leetcode.com");
        let conn = WinHttpConnect(session, PCWSTR(host.as_ptr()), INTERNET_DEFAULT_HTTPS_PORT, 0);
        if conn.is_null() {
            return Err(format!(
                "WinHttpConnect failed ({:?})",
                windows::core::Error::from_win32()
            ));
        }
        let _conn_guard = InternetHandle(conn);

        let verb = wide("POST");
        let path = wide("/graphql");
        let req = WinHttpOpenRequest(
            conn,
            PCWSTR(verb.as_ptr()),
            PCWSTR(path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if req.is_null() {
            return Err(format!(
                "WinHttpOpenRequest failed ({:?})",
                windows::core::Error::from_win32()
            ));
        }
        let _req_guard = InternetHandle(req);

        let headers = wide(
            "Content-Type: application/json\r\nAccept: application/json\r\nOrigin: https://leetcode.com\r\nReferer: https://leetcode.com/\r\n",
        );
        WinHttpAddRequestHeaders(
            req,
            &headers[..headers.len() - 1],
            WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE,
        )
        .map_err(|e| format!("AddRequestHeaders failed: {e}"))?;

        let body_bytes = payload.as_bytes();
        WinHttpSendRequest(
            req,
            None,
            Some(body_bytes.as_ptr() as *const _),
            body_bytes.len() as u32,
            body_bytes.len() as u32,
            0,
        )
        .map_err(|e| format!("Network request failed: {e}"))?;

        WinHttpReceiveResponse(req, std::ptr::null_mut())
            .map_err(|e| format!("Response receive failed: {e}"))?;

        let mut status_code: u32 = 0;
        let mut status_len: u32 = std::mem::size_of::<u32>() as u32;
        if WinHttpQueryHeaders(
            req,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status_code as *mut u32 as *mut _),
            &mut status_len,
            std::ptr::null_mut(),
        )
        .is_ok()
            && status_code >= 400
        {
            return Err(format!("HTTP {status_code} from LeetCode"));
        }

        let mut out = Vec::new();
        loop {
            let mut avail: u32 = 0;
            WinHttpQueryDataAvailable(req, &mut avail)
                .map_err(|e| format!("QueryDataAvailable failed: {e}"))?;
            if avail == 0 {
                break;
            }
            let mut buf = vec![0u8; avail as usize];
            let mut read: u32 = 0;
            WinHttpReadData(req, buf.as_mut_ptr() as *mut _, avail, &mut read)
                .map_err(|e| format!("ReadData failed: {e}"))?;
            if read == 0 {
                break;
            }
            out.extend_from_slice(&buf[..read as usize]);
            if out.len() > 2 * 1024 * 1024 {
                return Err("LeetCode response exceeded 2 MB limit".to_string());
            }
        }

        let text = String::from_utf8_lossy(&out).to_string();
        if status_code >= 400 {
            return Err(format!("HTTP {status_code} from LeetCode"));
        }
        Ok(text)
    }
}

pub fn fetch_leetcode_data(username: &str) -> Result<LeetCodeSnapshot, String> {
    let clean = normalize_username(username);
    let payload = build_graphql_payload(&clean);
    let raw = post_graphql(&payload)?;
    parse_graphql_response(&clean, &raw, Local::now().timestamp())
}

#[derive(Deserialize)]
struct GqlEnvelope {
    data: Option<GqlData>,
    errors: Option<Vec<GqlError>>,
}

#[derive(Deserialize)]
struct GqlError {
    message: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GqlData {
    active_daily_coding_challenge_question: Option<GqlDaily>,
    matched_user: Option<GqlMatchedUser>,
    recent_ac_submission_list: Option<Vec<GqlAcSub>>,
    user_contest_ranking: Option<GqlContestRanking>,
    user_contest_ranking_history: Option<Vec<GqlContestHistoryEntry>>,
}

#[derive(Deserialize)]
struct GqlDaily {
    date: String,
    link: String,
    question: GqlDailyQuestion,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GqlDailyQuestion {
    title: String,
    title_slug: String,
    difficulty: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GqlMatchedUser {
    username: Option<String>,
    submit_stats: Option<GqlSubmitStats>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GqlSubmitStats {
    ac_submission_num: Option<Vec<GqlDifficultyCount>>,
    total_submission_num: Option<Vec<GqlDifficultyCount>>,
}

#[derive(Deserialize)]
struct GqlDifficultyCount {
    difficulty: String,
    count: Option<u32>,
    submissions: Option<u64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GqlAcSub {
    title: Option<String>,
    title_slug: String,
    timestamp: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GqlContestRanking {
    attended_contests_count: Option<u32>,
    rating: Option<f64>,
    global_ranking: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GqlContestHistoryEntry {
    attended: Option<bool>,
    rating: Option<f64>,
    contest: Option<GqlContestMeta>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GqlContestMeta {
    title: Option<String>,
    start_time: Option<i64>,
}

pub fn parse_graphql_response(
    username: &str,
    raw_json: &str,
    now_ts: i64,
) -> Result<LeetCodeSnapshot, String> {
    let trimmed = raw_json.trim_start();
    if trimmed.starts_with('<') {
        return Err("LeetCode returned HTML/anti-bot page".to_string());
    }
    let env: GqlEnvelope =
        serde_json::from_str(raw_json).map_err(|e| format!("Invalid JSON response: {e}"))?;

    let err_msg = env.errors.as_ref().and_then(|errs| {
        errs.iter()
            .filter_map(|e| e.message.as_deref())
            .collect::<Vec<_>>()
            .join("; ")
            .into()
    });

    let Some(data) = env.data else {
        return Err(err_msg
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Empty GraphQL data".to_string()));
    };

    let mut last_error = err_msg.filter(|s| !s.is_empty());

    let canonical_username = data
        .matched_user
        .as_ref()
        .and_then(|u| u.username.clone())
        .unwrap_or_else(|| username.trim().to_string());

    let problems = data.matched_user.as_ref().and_then(|u| {
        let stats = u.submit_stats.as_ref()?;
        let mut ps = ProblemStats::default();
        if let Some(ac) = &stats.ac_submission_num {
            for item in ac {
                match item.difficulty.as_str() {
                    "All" => ps.total_solved = item.count,
                    "Easy" => ps.easy_solved = item.count,
                    "Medium" => ps.medium_solved = item.count,
                    "Hard" => ps.hard_solved = item.count,
                    _ => {}
                }
            }
        }
        if let Some(tot) = &stats.total_submission_num {
            for item in tot {
                if item.difficulty == "All" {
                    ps.total_submissions = item.submissions;
                }
            }
        }
        Some(ps)
    });

    if !username.trim().is_empty() && data.matched_user.is_none() && last_error.is_none() {
        last_error = Some(format!("User '{}' not found or restricted", username.trim()));
    }

    let effective_recent_ac = if data.matched_user.is_some() {
        data.recent_ac_submission_list.as_deref()
    } else {
        None
    };

    let daily = data.active_daily_coding_challenge_question.map(|d| {
        let (status, completed_date) = determine_daily_status(
            username,
            &d.date,
            &d.question.title_slug,
            effective_recent_ac,
            20,
        );
        DailyChallenge {
            date: d.date,
            title: d.question.title,
            title_slug: d.question.title_slug,
            difficulty: d.question.difficulty,
            link: d.link,
            status,
            completed_date,
        }
    });

    let mut history: Vec<RatingPoint> = data
        .user_contest_ranking_history
        .unwrap_or_default()
        .into_iter()
        .filter(|e| e.attended.unwrap_or(false))
        .filter_map(|e| {
            let rating = e.rating? as f32;
            let meta = e.contest?;
            Some(RatingPoint {
                rating,
                start_time: meta.start_time.unwrap_or(0),
                title: meta.title.unwrap_or_default(),
            })
        })
        .collect();
    history.sort_by_key(|p| p.start_time);

    let contest = if data.user_contest_ranking.is_some() || !history.is_empty() {
        let cr = data.user_contest_ranking;
        let attended_count = cr
            .as_ref()
            .and_then(|c| c.attended_contests_count)
            .or_else(|| (!history.is_empty()).then_some(history.len() as u32));
        let rating = cr
            .as_ref()
            .and_then(|c| c.rating.map(|r| r as f32))
            .or_else(|| history.last().map(|p| p.rating));
        let global_ranking = cr.as_ref().and_then(|c| c.global_ranking);
        Some(ContestStats {
            rating,
            global_ranking,
            attended_count,
            history,
        })
    } else {
        None
    };

    let recent_titles: Vec<String> = effective_recent_ac
        .unwrap_or_default()
        .iter()
        .filter_map(|s| s.title.clone().filter(|t| !t.trim().is_empty()))
        .take(5)
        .collect();

    if daily.is_none() && problems.is_none() && contest.is_none() {
        if let Some(err) = last_error {
            return Err(err);
        }
    }

    Ok(LeetCodeSnapshot {
        username: canonical_username,
        fetched_at_ts: now_ts,
        daily,
        problems,
        contest,
        recent_titles,
        last_error,
    })
}

fn determine_daily_status(
    username: &str,
    daily_date: &str,
    daily_slug: &str,
    recent_ac: Option<&[GqlAcSub]>,
    fetch_limit: usize,
) -> (DailyStatus, Option<String>) {
    if username.trim().is_empty() {
        return (DailyStatus::NoUsername, None);
    }
    let Some(subs) = recent_ac else {
        return (DailyStatus::Unavailable, None);
    };
    let mut oldest_utc_date: Option<String> = None;
    for sub in subs {
        if let Ok(ts) = sub.timestamp.trim().parse::<i64>() {
            if let Some(dt) = DateTime::<Utc>::from_timestamp(ts, 0) {
                let sub_date = dt.format("%Y-%m-%d").to_string();
                if sub.title_slug == daily_slug && sub_date == daily_date {
                    return (DailyStatus::Solved, Some(daily_date.to_string()));
                }
                if oldest_utc_date.as_ref().map_or(true, |old| &sub_date < old) {
                    oldest_utc_date = Some(sub_date);
                }
            }
        }
    }
    if subs.len() >= fetch_limit && oldest_utc_date.as_deref() >= Some(daily_date) {
        return (DailyStatus::UncertainRecentLimit, None);
    }
    (DailyStatus::NotSolved, None)
}

pub fn format_daily_display_date(yyyy_mm_dd: &str) -> String {
    if let Ok(nd) = chrono::NaiveDate::parse_from_str(yyyy_mm_dd.trim(), "%Y-%m-%d") {
        return nd.format("%b %e, %Y").to_string().replace("  ", " ");
    }
    yyyy_mm_dd.to_string()
}

pub fn format_short_date(ts: i64) -> String {
    if let Some(dt) = DateTime::<Utc>::from_timestamp(ts, 0) {
        return dt.format("%b %e").to_string().replace("  ", " ");
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_complete_graphql_response_and_detects_daily_solved() {
        let json = r#"{
            "data": {
                "activeDailyCodingChallengeQuestion": {
                    "date": "2026-12-03",
                    "link": "/problems/two-sum/",
                    "question": {
                        "title": "Two Sum",
                        "titleSlug": "two-sum",
                        "difficulty": "Easy"
                    }
                },
                "matchedUser": {
                    "username": "alice",
                    "submitStats": {
                        "acSubmissionNum": [
                            {"difficulty": "All", "count": 420, "submissions": 500},
                            {"difficulty": "Easy", "count": 150, "submissions": 180},
                            {"difficulty": "Medium", "count": 210, "submissions": 240},
                            {"difficulty": "Hard", "count": 60, "submissions": 80}
                        ],
                        "totalSubmissionNum": [
                            {"difficulty": "All", "count": 450, "submissions": 980}
                        ]
                    }
                },
                "recentAcSubmissionList": [
                    {"id": "1", "title": "Two Sum", "titleSlug": "two-sum", "timestamp": "1796290000"}
                ],
                "userContestRanking": {
                    "attendedContestsCount": 14,
                    "rating": 1716.4,
                    "globalRanking": 54321
                },
                "userContestRankingHistory": [
                    {"attended": false, "rating": 1500.0, "contest": {"title": "W1", "startTime": 1700000000}},
                    {"attended": true, "rating": 1620.0, "contest": {"title": "W2", "startTime": 1700600000}},
                    {"attended": true, "rating": 1716.4, "contest": {"title": "W3", "startTime": 1701200000}}
                ]
            }
        }"#;
        // 1796290000 in UTC is 2026-12-03
        let snap = parse_graphql_response("alice", json, 1796291000).unwrap();
        assert_eq!(snap.username, "alice");
        let daily = snap.daily.unwrap();
        assert_eq!(daily.title, "Two Sum");
        assert_eq!(daily.status, DailyStatus::Solved);
        assert_eq!(daily.completed_date.as_deref(), Some("2026-12-03"));
        assert_eq!(daily.full_url(), "https://leetcode.com/problems/two-sum/");

        let probs = snap.problems.unwrap();
        assert_eq!(probs.total_solved, Some(420));
        assert_eq!(probs.easy_solved, Some(150));
        assert_eq!(probs.medium_solved, Some(210));
        assert_eq!(probs.hard_solved, Some(60));
        assert_eq!(probs.total_submissions, Some(980));

        let contest = snap.contest.unwrap();
        assert_eq!(contest.rating.unwrap().round() as i32, 1716);
        assert_eq!(contest.global_ranking, Some(54321));
        assert_eq!(contest.attended_count, Some(14));
        assert_eq!(contest.history.len(), 2);
    }

    #[test]
    fn normalizes_username_and_url_inputs() {
        assert_eq!(normalize_username("  @alice  "), "alice");
        assert_eq!(
            normalize_username("https://leetcode.com/u/neal_wu/"),
            "neal_wu"
        );
        assert_eq!(normalize_username("leetcode.com/alice/submissions"), "alice");
    }

    #[test]
    fn distinguishes_unavailable_and_not_solved_and_limit_uncertain() {
        let json_missing_ac = r#"{
            "data": {
                "activeDailyCodingChallengeQuestion": {
                    "date": "2026-12-03",
                    "link": "/problems/two-sum/",
                    "question": {"title": "Two Sum", "titleSlug": "two-sum", "difficulty": "Easy"}
                },
                "matchedUser": {"username": "bob", "submitStats": null},
                "recentAcSubmissionList": null,
                "userContestRanking": null,
                "userContestRankingHistory": null
            }
        }"#;
        let snap = parse_graphql_response("bob", json_missing_ac, 1796291000).unwrap();
        assert_eq!(snap.daily.unwrap().status, DailyStatus::Unavailable);
        assert!(snap.contest.is_none());

        // 20 submissions all on 2026-12-03, none matching -> UncertainRecentLimit
        let subs: Vec<GqlAcSub> = (0..20)
            .map(|i| GqlAcSub {
                title: Some(format!("Other {i}")),
                title_slug: format!("other-{i}"),
                timestamp: "1796290000".to_string(),
            })
            .collect();
        let (st, _) = determine_daily_status("bob", "2026-12-03", "two-sum", Some(&subs), 20);
        assert_eq!(st, DailyStatus::UncertainRecentLimit);

        // Fewer than limit and none matching -> NotSolved
        let (st2, _) =
            determine_daily_status("bob", "2026-12-03", "two-sum", Some(&subs[..3]), 20);
        assert_eq!(st2, DailyStatus::NotSolved);
    }

    #[test]
    fn case_insensitive_staleness_and_query_url_normalization() {
        assert_eq!(
            normalize_username("HTTPS://LeetCode.COM/u/Alice_99/?tab=stats#top"),
            "Alice_99"
        );
        let snap = LeetCodeSnapshot {
            username: "Alice_99".to_string(),
            fetched_at_ts: 1796290000,
            ..Default::default()
        };
        assert!(!snap.is_stale(1796290100, "alice_99"));
        assert!(snap.is_stale(1796280000, "alice_99")); // backward clock
        assert!(snap.is_stale(1796290000 + 20 * 60, "alice_99"));
        assert!(snap.is_stale(1796290100, "other_user"));
    }
}
