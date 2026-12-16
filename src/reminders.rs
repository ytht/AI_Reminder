use crate::util::{civil_from_days, clock_text, days_from_civil, exe_dir, now, sanitize, system_time, today_zero};
use std::path::PathBuf;

pub const ONCE: u8 = 0;
pub const DAILY: u8 = 1;
pub const WEEKLY: u8 = 2;

/// 提醒类型下拉的文案，索引即 mode：0/1/2 为原有类型，3..9 对应周一..周日。
pub const TYPE_LABELS: [&str; 10] = [
    "每天重复",
    "指定日期时间",
    "倒计时（秒）",
    "每周一",
    "每周二",
    "每周三",
    "每周四",
    "每周五",
    "每周六",
    "每周日",
];
pub const WEEKDAY_NAMES: [&str; 7] = ["一", "二", "三", "四", "五", "六", "日"];

/// 伪 epoch 的第 0 天（1970-01-01）是周四，0=周一 … 6=周日。
pub fn weekday_of(t: i64) -> usize {
    ((t.div_euclid(86400) + 3).rem_euclid(7)) as usize
}

/// WEEKLY 的 due 编码：weekday * 86400 + 当天秒数。
pub fn weekly_index(due: i64) -> usize {
    due.div_euclid(86400).clamp(0, 6) as usize
}

/// 列表里显示的类型简称。
pub fn kind_text(r: &Reminder) -> String {
    match r.kind {
        DAILY => "每天".to_string(),
        WEEKLY => "每周".to_string(),
        _ => "一次".to_string(),
    }
}

#[derive(Clone)]
pub struct Reminder {
    pub id: u64,
    pub kind: u8,
    pub due: i64,
    pub last: i64,
    pub label: String,
    pub text: String,
}

pub struct Store {
    pub items: Vec<Reminder>,
    pub next_id: u64,
    path: PathBuf,
}

/// 某年某月的实际天数（含闰年判断），用于校验"指定日期时间"。
fn days_in_month(y: i32, m: i32) -> i32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

fn parse_hhmm(s: &str) -> Option<(i32, i32)> {
    let p: Vec<&str> = s.trim().split(':').collect();
    if p.len() != 2 {
        return None;
    }
    let h = p[0].trim().parse::<i32>().ok()?;
    let m = p[1].trim().parse::<i32>().ok()?;
    if (0..24).contains(&h) && (0..60).contains(&m) {
        Some((h, m))
    } else {
        None
    }
}

impl Store {
    pub fn load() -> Self {
        let path = exe_dir().join("reminders.dat");
        let mut items = Vec::new();
        let mut next_id = 1u64;
        if let Ok(s) = std::fs::read_to_string(&path) {
            for line in s.lines() {
                let f: Vec<&str> = line.split('\t').collect();
                if f.len() < 6 {
                    continue;
                }
                let id = f[0].parse::<u64>().unwrap_or(0);
                let kind = f[1].parse::<u8>().unwrap_or(ONCE);
                let due = f[2].parse::<i64>().unwrap_or(0);
                let last = f[3].parse::<i64>().unwrap_or(0);
                next_id = next_id.max(id + 1);
                items.push(Reminder {
                    id,
                    kind,
                    due,
                    last,
                    label: f[4].to_string(),
                    text: f[5].to_string(),
                });
            }
        }
        let mut s = Store { items, next_id, path };
        if s.quiet_past(now()) {
            let _ = s.save();
        }
        s
    }

    /// 启动或从暂停恢复时，不要因为"今天这个周期的提醒时刻已经过了"而立刻弹窗。
    /// 返回是否有条目被更新。
    pub fn quiet_past(&mut self, t: i64) -> bool {
        let z = today_zero(t);
        let wd = weekday_of(t);
        let mut changed = false;
        for r in self.items.iter_mut() {
            if r.kind == DAILY || r.kind == WEEKLY {
                if r.kind == WEEKLY && weekly_index(r.due) != wd {
                    continue;
                }
                let due_today = z + r.due.rem_euclid(86400);
                if t >= due_today && r.last < due_today {
                    r.last = due_today;
                    changed = true;
                }
            }
        }
        changed
    }

    /// 从暂停恢复时调用：跳过暂停期间已过期的提醒（周期提醒静默到下一周期，
    /// 过期的一次性提醒直接移除）。返回被跳过的一次性提醒条数。
    pub fn skip_overdue_once(&mut self, t: i64) -> usize {
        let before = self.items.len();
        self.items
            .retain(|r| !(r.kind == ONCE && t >= r.due && r.last < r.due));
        let skipped = before - self.items.len();
        let quiet = self.quiet_past(t);
        if skipped > 0 || quiet {
            let _ = self.save();
        }
        skipped
    }

    /// 原子写入：先写临时文件再重命名，避免写入中途崩溃导致数据文件被截断。
    /// 返回是否保存成功（程序目录无写权限时返回 false）。
    pub fn save(&self) -> bool {
        let mut out = String::new();
        for r in &self.items {
            out.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\t{}\n",
                r.id,
                r.kind,
                r.due,
                r.last,
                sanitize(&r.label),
                sanitize(&r.text)
            ));
        }
        let tmp = self.path.with_extension("dat.tmp");
        if std::fs::write(&tmp, out).is_err() {
            return false;
        }
        std::fs::rename(&tmp, &self.path).is_ok()
    }

    /// mode: 0=每天, 1=指定日期时间, 2=倒计时(秒), 3..9=每周一..每周日
    pub fn add_from_input(&mut self, mode: usize, time_str: &str, text: &str) -> Result<String, String> {
        let t = now();
        let txt = sanitize(text.trim());
        let text = if txt.is_empty() {
            "该休息一下啦".to_string()
        } else {
            txt
        };
        let (kind, due, label) = match mode {
            0 => {
                let (h, m) = parse_hhmm(time_str)
                    .ok_or_else(|| "每天提醒请填 HH:MM，例如 09:30".to_string())?;
                (
                    DAILY,
                    h as i64 * 3600 + m as i64 * 60,
                    format!("每天 {:02}:{:02}", h, m),
                )
            }
            1 => {
                let parts: Vec<&str> = time_str.split_whitespace().collect();
                if parts.len() != 2 {
                    return Err("请填 YYYY-MM-DD HH:MM，例如 2026-11-20 14:00".into());
                }
                let (h, m) = parse_hhmm(parts[1])
                    .ok_or_else(|| "时间部分请填 HH:MM".to_string())?;
                let dp: Vec<&str> = parts[0].split('-').collect();
                let (y, mo, d) = if dp.len() == 3 {
                    (
                        dp[0].parse::<i32>().map_err(|_| "年份格式不对")?,
                        dp[1].parse::<i32>().map_err(|_| "月份格式不对")?,
                        dp[2].parse::<i32>().map_err(|_| "日期格式不对")?,
                    )
                } else if dp.len() == 2 {
                    (
                        system_time().wYear as i32,
                        dp[0].parse::<i32>().map_err(|_| "月份格式不对")?,
                        dp[1].parse::<i32>().map_err(|_| "日期格式不对")?,
                    )
                } else {
                    return Err("日期格式不对".into());
                };
                if y < 2000 || y > 2200 || !(1..=12).contains(&mo) || d < 1 || d > days_in_month(y, mo) {
                    return Err("日期超出范围".into());
                }
                let due = days_from_civil(y, mo, d) * 86400 + h as i64 * 3600 + m as i64 * 60;
                (
                    ONCE,
                    due,
                    format!("{:04}-{:02}-{:02} {:02}:{:02}", y, mo, d, h, m),
                )
            }
            2 => {
                let n = time_str
                    .trim()
                    .parse::<i64>()
                    .map_err(|_| "倒计时请填秒数，例如 60")?;
                // 原上限 10080 分钟 = 7 天，换算成秒保持同等最长时长。
                if !(1..=604800).contains(&n) {
                    return Err("秒数请在 1 ~ 604800 之间".into());
                }
                let due = t + n;
                (
                    ONCE,
                    due,
                    format!("{} 秒后 · {}", n, clock_text(due)),
                )
            }
            m if (3..=9).contains(&m) => {
                let (h, min) = parse_hhmm(time_str)
                    .ok_or_else(|| "每周提醒请填 HH:MM，例如 09:30".to_string())?;
                let wd = m - 3;
                (
                    WEEKLY,
                    wd as i64 * 86400 + h as i64 * 3600 + min as i64 * 60,
                    format!("每周{} {:02}:{:02}", WEEKDAY_NAMES[wd], h, min),
                )
            }
            _ => return Err("未知的提醒类型".into()),
        };
        // 新增提醒时，如果设定的触发时刻在今天且已经过去，就当作已触发过，
        // 避免刚添加就弹出提醒窗口：周期提醒留到下一个周期，一次提醒则不再弹。
        let mut last = 0i64;
        match kind {
            DAILY | WEEKLY => {
                let due_today = today_zero(t) + due.rem_euclid(86400);
                let today_matches = kind == DAILY || weekday_of(t) == weekly_index(due);
                if today_matches && t >= due_today {
                    last = due_today;
                }
            }
            // 指定日期时间（mode 1）填了今天已过去的时刻；倒计时的 due 必定在未来。
            ONCE if mode == 1 && t >= due => last = due,
            _ => {}
        }
        let skipped = last > 0;
        let id = self.next_id;
        self.next_id += 1;
        self.items.push(Reminder {
            id,
            kind,
            due,
            last,
            label: label.clone(),
            text,
        });
        self.items.sort_by_key(|r| (r.kind, r.due));
        let saved = self.save();
        let suffix = if !saved {
            " · 保存失败，请检查程序目录写权限"
        } else if skipped {
            "（今天的时间已过，已跳过）"
        } else {
            ""
        };
        Ok(format!("{}{}", label, suffix))
    }

    pub fn remove(&mut self, idx: usize) {
        if idx < self.items.len() {
            self.items.remove(idx);
            let _ = self.save();
        }
    }

    /// 返回本次需要弹出的提醒文字，并更新触发状态。
    pub fn tick(&mut self, t: i64) -> Vec<String> {
        let z = today_zero(t);
        let wd = weekday_of(t);
        let mut fired = Vec::new();
        let mut gone = Vec::new();
        for (i, r) in self.items.iter_mut().enumerate() {
            if r.kind == DAILY || r.kind == WEEKLY {
                let on_day = r.kind == DAILY || weekly_index(r.due) == wd;
                let due_today = z + r.due.rem_euclid(86400);
                if on_day && t >= due_today && r.last < due_today {
                    r.last = due_today;
                    fired.push(r.text.clone());
                }
            } else if t >= r.due && r.last < r.due {
                fired.push(r.text.clone());
                gone.push(i);
            }
        }
        for i in gone.into_iter().rev() {
            self.items.remove(i);
        }
        if !fired.is_empty() {
            let _ = self.save();
        }
        fired
    }

    pub fn snooze(&mut self, text: &str, minutes: i64) {
        let due = now() + minutes * 60;
        let id = self.next_id;
        self.next_id += 1;
        self.items.push(Reminder {
            id,
            kind: ONCE,
            due,
            last: 0,
            label: format!("稍后提醒 · {}", clock_text(due)),
            text: text.to_string(),
        });
        self.items.sort_by_key(|r| (r.kind, r.due));
        let _ = self.save();
    }
}

pub fn time_hint(mode: usize) -> &'static str {
    match mode {
        0 | 3..=9 => "时间  HH:MM",
        1 => "时间  YYYY-MM-DD HH:MM",
        2 => "秒数",
        _ => "时间",
    }
}

pub fn time_example(mode: usize) -> String {
    match mode {
        0 | 3..=9 => "09:30".to_string(),
        1 => {
            let (y, m, d) = civil_from_days((now() + 86400).div_euclid(86400));
            format!("{:04}-{:02}-{:02} 09:00", y, m, d)
        }
        2 => "60".to_string(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(tag: &str, items: Vec<Reminder>) -> Store {
        Store {
            items,
            next_id: 100,
            path: std::env::temp_dir().join(format!("ai_reminder_test_{}.dat", tag)),
        }
    }

    #[test]
    fn days_in_month_handles_leap_years() {
        assert_eq!(days_in_month(2026, 2), 28);
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2000, 2), 29);
        assert_eq!(days_in_month(1900, 2), 28);
        assert_eq!(days_in_month(2026, 4), 30);
        assert_eq!(days_in_month(2026, 12), 31);
    }

    #[test]
    fn rejects_impossible_date() {
        let mut s = mk("date", Vec::new());
        assert!(s.add_from_input(1, "2026-02-31 09:00", "x").is_err());
        assert!(s.add_from_input(1, "2026-02-28 09:00", "x").is_ok());
        assert!(s.add_from_input(1, "2024-02-29 09:00", "x").is_ok());
        assert!(s.add_from_input(1, "2026-02-29 09:00", "x").is_err());
        let _ = std::fs::remove_file(&s.path);
    }

    #[test]
    fn quiet_past_skips_today_even_with_old_last() {
        let t = 20000 * 86400 + 10 * 3600; // 某天 10:00
        let z = today_zero(t);
        let due = 9 * 3600 + 30 * 60;
        let mut s = mk(
            "quiet",
            vec![Reminder {
                id: 1,
                kind: DAILY,
                due,
                last: z - 86400 + due, // 昨天已触发
                label: "每天 09:30".into(),
                text: "x".into(),
            }],
        );
        assert!(s.quiet_past(t));
        assert_eq!(s.items[0].last, z + due);
        let _ = std::fs::remove_file(&s.path);
    }

    #[test]
    fn skip_overdue_once_removes_expired_once_only() {
        let t = 20000 * 86400 + 10 * 3600;
        let mut s = mk(
            "skip",
            vec![
                Reminder { id: 1, kind: ONCE, due: t - 60, last: 0, label: "".into(), text: "过期".into() },
                Reminder { id: 2, kind: ONCE, due: t + 60, last: 0, label: "".into(), text: "未来".into() },
                Reminder { id: 3, kind: DAILY, due: 9 * 3600, last: 0, label: "".into(), text: "每天".into() },
            ],
        );
        let skipped = s.skip_overdue_once(t);
        assert_eq!(skipped, 1);
        assert_eq!(s.items.len(), 2);
        assert!(s.items.iter().all(|r| r.id != 1));
        assert_eq!(s.items.iter().find(|r| r.id == 3).unwrap().last, today_zero(t) + 9 * 3600);
        let _ = std::fs::remove_file(&s.path);
    }

    #[test]
    fn tick_fires_once_and_removes_it() {
        let t = 20000 * 86400 + 10 * 3600;
        let mut s = mk(
            "tick",
            vec![Reminder { id: 1, kind: ONCE, due: t - 1, last: 0, label: "".into(), text: "一次".into() }],
        );
        let fired = s.tick(t);
        assert_eq!(fired, vec!["一次".to_string()]);
        assert!(s.items.is_empty());
        let _ = std::fs::remove_file(&s.path);
    }
}
