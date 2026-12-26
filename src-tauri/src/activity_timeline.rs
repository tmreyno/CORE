// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Enhanced activity timeline with visualization data.
//!
//! Provides:
//! - Timeline data for visualization (heatmap, charts)
//! - Activity aggregation and binning
//! - Work pattern analysis
//! - Exportable timeline reports

use crate::project::FFXProject;
use chrono::{Datelike, Timelike};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

// Compare absolute instants across offsets. Preserve the source strings in
// exported records. Summaries use UTC so equal instants share a bin.
fn utc(s: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    chrono::DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|dt| dt.to_utc())
}

pub(crate) fn activity_key(s: &str) -> (bool, Option<chrono::DateTime<chrono::Utc>>) {
    let time = utc(s);
    (time.is_none(), time)
}

/// Timeline visualization data
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimelineVisualization {
    /// Timeline summary
    pub summary: TimelineSummary,
    /// Hourly activity heatmap data
    pub heatmap: ActivityHeatmap,
    /// Daily activity chart data
    pub daily_chart: Vec<DailyActivity>,
    /// Activity distribution by type
    pub type_distribution: Vec<TypeDistribution>,
    /// Activity by user
    pub user_activity: Vec<UserActivity>,
    /// Peak activity periods
    pub peak_periods: Vec<PeakPeriod>,
    /// Activity trends
    pub trends: ActivityTrends,
}

/// Timeline summary statistics
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimelineSummary {
    /// Total activities
    pub total_activities: usize,
    /// Unique users
    pub unique_users: usize,
    /// Date range (start, end)
    pub date_range: (String, String),
    /// Total duration (hours)
    pub total_duration_hours: f64,
    /// Most active day
    pub most_active_day: String,
    /// Most active hour
    pub most_active_hour: u32,
    /// Average activities per session
    pub avg_activities_per_session: f64,
}

/// Activity heatmap data (24 hours x 7 days)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivityHeatmap {
    /// Heatmap data [day][hour] = count
    /// Days: 0=Sunday, 1=Monday, ..., 6=Saturday
    pub data: Vec<Vec<usize>>,
    /// Maximum value (for color scaling)
    pub max_value: usize,
    /// Labels for days
    pub day_labels: Vec<String>,
    /// Labels for hours
    pub hour_labels: Vec<String>,
}

/// Daily activity data
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailyActivity {
    /// Date (YYYY-MM-DD)
    pub date: String,
    /// Day of week (0=Sunday)
    pub day_of_week: u32,
    /// Total activities
    pub count: usize,
    /// Activities by type
    pub by_type: HashMap<String, usize>,
    /// Duration (minutes)
    pub duration_minutes: f64,
    /// Unique users active
    pub unique_users: usize,
}

/// Activity distribution by type
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypeDistribution {
    /// Activity type
    pub activity_type: String,
    /// Count
    pub count: usize,
    /// Percentage
    pub percentage: f64,
    /// Color for visualization
    pub color: String,
}

/// User activity data
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserActivity {
    /// User name
    pub user: String,
    /// Total activities
    pub total_activities: usize,
    /// Activities by type
    pub by_type: HashMap<String, usize>,
    /// First activity timestamp
    pub first_activity: String,
    /// Last activity timestamp
    pub last_activity: String,
    /// Active days count
    pub active_days: usize,
}

/// Peak activity period
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PeakPeriod {
    /// Start time
    pub start_time: String,
    /// End time
    pub end_time: String,
    /// Duration (minutes)
    pub duration_minutes: f64,
    /// Activity count
    pub activity_count: usize,
    /// Activities per minute
    pub activities_per_minute: f64,
    /// Description
    pub description: String,
}

/// Activity trends over time
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivityTrends {
    /// Overall trend (increasing, decreasing, stable)
    pub overall_trend: String,
    /// Trend by activity type
    pub by_type: HashMap<String, String>,
    /// Weekly average activities
    pub weekly_avg: f64,
    /// Trend confidence (0-1)
    pub confidence: f64,
    /// Insights
    pub insights: Vec<String>,
}

/// Timeline export format
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimelineExport {
    /// Export metadata
    pub metadata: ExportMetadata,
    /// All activities in export
    pub activities: Vec<ActivityExportEntry>,
    /// Statistics
    pub statistics: TimelineSummary,
}

/// Export metadata
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportMetadata {
    /// Project name
    pub project_name: String,
    /// Export date
    pub export_date: String,
    /// Exported by user
    pub exported_by: String,
    /// Export format version
    pub format_version: String,
}

/// Activity export entry
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivityExportEntry {
    /// Timestamp
    pub timestamp: String,
    /// Activity type
    pub activity_type: String,
    /// Description
    pub description: String,
    /// User
    pub user: String,
    /// Details (JSON)
    pub details: serde_json::Value,
}

/// Compute timeline visualization data
pub fn compute_timeline_visualization(project: &FFXProject) -> TimelineVisualization {
    let summary = compute_timeline_summary(project);
    let heatmap = compute_activity_heatmap(project);
    let daily_chart = compute_daily_activities(project);
    let type_distribution = compute_type_distribution(project);
    let user_activity = compute_user_activity(project);
    let peak_periods = identify_peak_periods(project);
    let trends = analyze_activity_trends(project);

    TimelineVisualization {
        summary,
        heatmap,
        daily_chart,
        type_distribution,
        user_activity,
        peak_periods,
        trends,
    }
}

/// Compute timeline summary
fn compute_timeline_summary(project: &FFXProject) -> TimelineSummary {
    let activities = &project.activity_log;
    let total_activities = activities.len();

    if total_activities == 0 {
        return TimelineSummary {
            total_activities: 0,
            unique_users: 0,
            date_range: (String::new(), String::new()),
            total_duration_hours: 0.0,
            most_active_day: String::new(),
            most_active_hour: 0,
            avg_activities_per_session: 0.0,
        };
    }

    // Unique users
    let unique_users: std::collections::HashSet<_> =
        activities.iter().map(|a| a.user.clone()).collect();

    // Date range
    let timestamps: Vec<_> = activities
        .iter()
        .filter_map(|a| utc(&a.timestamp))
        .collect();

    let (start, end) = if !timestamps.is_empty() {
        let min = timestamps.iter().min().expect("timestamps is non-empty");
        let max = timestamps.iter().max().expect("timestamps is non-empty");
        (min.to_rfc3339(), max.to_rfc3339())
    } else {
        (String::new(), String::new())
    };

    // Total duration
    let total_duration_hours = if timestamps.len() >= 2 {
        let duration = timestamps
            .iter()
            .max()
            .expect("len >= 2")
            .signed_duration_since(*timestamps.iter().min().expect("len >= 2"));
        duration.as_seconds_f64() / 3600.0
    } else {
        0.0
    };

    // Most active day and hour
    let mut day_counts: HashMap<chrono::NaiveDate, usize> = HashMap::new();
    let mut hour_counts: HashMap<u32, usize> = HashMap::new();

    for dt in &timestamps {
        let date = dt.date_naive();
        *day_counts.entry(date).or_insert(0) += 1;
        *hour_counts.entry(dt.hour()).or_insert(0) += 1;
    }

    // Resolve ties to the earliest UTC bin, independent of hash iteration order.
    let most_active_day = day_counts
        .iter()
        .max_by_key(|(bin, count)| (**count, std::cmp::Reverse(*bin)))
        .map(|(day, _)| day.to_string())
        .unwrap_or_default();

    let most_active_hour = hour_counts
        .iter()
        .max_by_key(|(bin, count)| (**count, std::cmp::Reverse(*bin)))
        .map(|(hour, _)| *hour)
        .unwrap_or(0);

    // Average activities per session
    let session_count = project.sessions.len().max(1);
    let avg_activities_per_session = total_activities as f64 / session_count as f64;

    TimelineSummary {
        total_activities,
        unique_users: unique_users.len(),
        date_range: (start, end),
        total_duration_hours,
        most_active_day,
        most_active_hour,
        avg_activities_per_session,
    }
}

/// Compute activity heatmap (day of week x hour of day)
fn compute_activity_heatmap(project: &FFXProject) -> ActivityHeatmap {
    let mut data = vec![vec![0usize; 24]; 7]; // 7 days x 24 hours
    let mut max_value = 0usize;

    for activity in &project.activity_log {
        if let Some(dt) = utc(&activity.timestamp) {
            let day = dt.weekday().num_days_from_sunday() as usize;
            let hour = dt.hour() as usize;
            data[day][hour] += 1;
            max_value = max_value.max(data[day][hour]);
        }
    }

    ActivityHeatmap {
        data,
        max_value,
        day_labels: vec![
            "Sun".to_string(),
            "Mon".to_string(),
            "Tue".to_string(),
            "Wed".to_string(),
            "Thu".to_string(),
            "Fri".to_string(),
            "Sat".to_string(),
        ],
        hour_labels: (0..24).map(|h| format!("{:02}:00", h)).collect(),
    }
}

/// Compute daily activities
fn compute_daily_activities(project: &FFXProject) -> Vec<DailyActivity> {
    let mut daily_map = BTreeMap::new();
    let mut users = std::collections::HashSet::new();

    for activity in &project.activity_log {
        if let Some(dt) = utc(&activity.timestamp) {
            let date = dt.date_naive();
            let entry = daily_map.entry(date).or_insert_with(|| DailyActivity {
                date: date.to_string(),
                day_of_week: dt.weekday().num_days_from_sunday(),
                count: 0,
                by_type: HashMap::new(),
                duration_minutes: 0.0,
                unique_users: 0,
            });

            entry.count += 1;
            if users.insert((date, &activity.user)) {
                entry.unique_users += 1;
            }
            *entry.by_type.entry(activity.action.clone()).or_insert(0) += 1;
        }
    }

    daily_map.into_values().collect()
}

/// Compute type distribution
fn compute_type_distribution(project: &FFXProject) -> Vec<TypeDistribution> {
    let mut type_counts: BTreeMap<String, usize> = BTreeMap::new();
    let total = project.activity_log.len();

    for activity in &project.activity_log {
        *type_counts.entry(activity.action.clone()).or_insert(0) += 1;
    }

    let colors = vec![
        "#3B82F6", "#10B981", "#F59E0B", "#EF4444", "#8B5CF6", "#EC4899", "#06B6D4", "#84CC16",
        "#F97316", "#6366F1",
    ];

    let mut result: Vec<_> = type_counts
        .into_iter()
        .enumerate()
        .map(|(i, (activity_type, count))| TypeDistribution {
            activity_type,
            count,
            percentage: if total > 0 {
                (count as f64 / total as f64) * 100.0
            } else {
                0.0
            },
            color: colors[i % colors.len()].to_string(),
        })
        .collect();

    result.sort_by_key(|entry| std::cmp::Reverse(entry.count));
    result
}

/// Compute user activity
fn compute_user_activity(project: &FFXProject) -> Vec<UserActivity> {
    let mut user_map: HashMap<String, UserActivity> = HashMap::new();

    for activity in &project.activity_log {
        let entry = user_map
            .entry(activity.user.clone())
            .or_insert(UserActivity {
                user: activity.user.clone(),
                total_activities: 0,
                by_type: HashMap::new(),
                first_activity: String::new(),
                last_activity: String::new(),
                active_days: 0,
            });

        entry.total_activities += 1;
        *entry.by_type.entry(activity.action.clone()).or_insert(0) += 1;

        if let Some(t) = utc(&activity.timestamp) {
            if utc(&entry.first_activity).is_none_or(|v| t < v) {
                entry.first_activity = activity.timestamp.clone();
            }
            if utc(&entry.last_activity).is_none_or(|v| t > v) {
                entry.last_activity = activity.timestamp.clone();
            }
        }
    }

    // Count active days per user
    for (user, entry) in user_map.iter_mut() {
        let dates: std::collections::HashSet<_> = project
            .activity_log
            .iter()
            .filter(|a| a.user == *user)
            .filter_map(|a| utc(&a.timestamp).map(|dt| dt.format("%Y-%m-%d").to_string()))
            .collect();
        entry.active_days = dates.len();
    }

    let mut result: Vec<_> = user_map.into_values().collect();
    result.sort_by(|a, b| {
        b.total_activities
            .cmp(&a.total_activities)
            .then_with(|| a.user.cmp(&b.user))
    });
    result
}

/// Identify peak activity periods
fn identify_peak_periods(project: &FFXProject) -> Vec<PeakPeriod> {
    // Group activities into 30-minute windows
    let mut windows = BTreeMap::new();

    for activity in &project.activity_log {
        if let Some(dt) = utc(&activity.timestamp) {
            // Round down to 30-minute window
            let window_start = dt
                .with_minute((dt.minute() / 30) * 30)
                .expect("valid minute value")
                .with_second(0)
                .and_then(|d| d.with_nanosecond(0))
                .expect("valid second and fraction");
            *windows.entry(window_start).or_insert(0usize) += 1;
        }
    }

    // Find top 5 peak periods
    let mut peaks: Vec<_> = windows
        .into_iter()
        .map(|(start_dt, count)| {
            let end_dt = start_dt + chrono::Duration::minutes(30);

            PeakPeriod {
                start_time: start_dt.to_rfc3339(),
                end_time: end_dt.to_rfc3339(),
                duration_minutes: 30.0,
                activity_count: count,
                activities_per_minute: count as f64 / 30.0,
                description: format!("{} activities in 30 minutes", count),
            }
        })
        .collect();

    // Stable sort retains chronological order for ties.
    peaks.sort_by_key(|entry| std::cmp::Reverse(entry.activity_count));
    peaks.truncate(5);
    peaks
}

/// Analyze activity trends
fn analyze_activity_trends(project: &FFXProject) -> ActivityTrends {
    let daily_activities = compute_daily_activities(project);

    if daily_activities.len() < 2 {
        return ActivityTrends {
            overall_trend: "stable".to_string(),
            by_type: HashMap::new(),
            weekly_avg: 0.0,
            confidence: 0.0,
            insights: vec!["Insufficient data for trend analysis".to_string()],
        };
    }

    // Split into first and second half
    let mid = daily_activities.len() / 2;
    let first_half: Vec<_> = daily_activities[..mid].to_vec();
    let second_half: Vec<_> = daily_activities[mid..].to_vec();

    let first_avg =
        first_half.iter().map(|d| d.count).sum::<usize>() as f64 / first_half.len() as f64;
    let second_avg =
        second_half.iter().map(|d| d.count).sum::<usize>() as f64 / second_half.len() as f64;

    let change = (second_avg - first_avg) / first_avg;
    let overall_trend = if change > 0.2 {
        "increasing"
    } else if change < -0.2 {
        "decreasing"
    } else {
        "stable"
    };

    // Weekly average
    let total_days = daily_activities.len() as f64;
    let total_activities: usize = daily_activities.iter().map(|d| d.count).sum();
    let weekly_avg = (total_activities as f64 / total_days) * 7.0;

    // Confidence based on data points
    let confidence = (daily_activities.len() as f64 / 30.0).min(1.0);

    // Generate insights
    let mut insights = Vec::new();
    if overall_trend == "increasing" {
        insights.push(format!(
            "Activity increased by {:.1}% in recent period",
            change * 100.0
        ));
    } else if overall_trend == "decreasing" {
        insights.push(format!(
            "Activity decreased by {:.1}% in recent period",
            change.abs() * 100.0
        ));
    }

    if weekly_avg > 100.0 {
        insights.push("High activity level maintained".to_string());
    }

    // Compute per-type trends by comparing first half vs second half
    let mut by_type: HashMap<String, String> = HashMap::new();

    // Collect all activity types
    let mut all_types: std::collections::HashSet<String> = std::collections::HashSet::new();
    for day in &daily_activities {
        for key in day.by_type.keys() {
            all_types.insert(key.clone());
        }
    }

    for activity_type in &all_types {
        let first_total: usize = first_half
            .iter()
            .map(|d| d.by_type.get(activity_type).copied().unwrap_or(0))
            .sum();
        let second_total: usize = second_half
            .iter()
            .map(|d| d.by_type.get(activity_type).copied().unwrap_or(0))
            .sum();

        let first_type_avg = first_total as f64 / first_half.len() as f64;
        let second_type_avg = second_total as f64 / second_half.len() as f64;

        let type_trend = if first_type_avg < 0.01 {
            if second_type_avg > 0.0 {
                "increasing"
            } else {
                "stable"
            }
        } else {
            let type_change = (second_type_avg - first_type_avg) / first_type_avg;
            if type_change > 0.2 {
                "increasing"
            } else if type_change < -0.2 {
                "decreasing"
            } else {
                "stable"
            }
        };

        by_type.insert(activity_type.clone(), type_trend.to_string());
    }

    ActivityTrends {
        overall_trend: overall_trend.to_string(),
        by_type,
        weekly_avg,
        confidence,
        insights,
    }
}

/// Export timeline to JSON
pub fn export_timeline(project: &FFXProject, exported_by: String) -> TimelineExport {
    let mut activities: Vec<ActivityExportEntry> = project
        .activity_log
        .iter()
        .map(|a| ActivityExportEntry {
            timestamp: a.timestamp.clone(),
            activity_type: a.action.clone(),
            description: a.description.clone(),
            user: a.user.clone(),
            details: a
                .details
                .as_ref()
                .map(|d| serde_json::to_value(d).unwrap_or(serde_json::Value::Null))
                .unwrap_or(serde_json::Value::Null),
        })
        .collect();

    activities.sort_by_cached_key(|a| activity_key(&a.timestamp));
    let statistics = compute_timeline_summary(project);

    TimelineExport {
        metadata: ExportMetadata {
            project_name: project.name.clone(),
            export_date: chrono::Utc::now().to_rfc3339(),
            exported_by,
            format_version: "1.0".to_string(),
        },
        activities,
        statistics,
    }
}

// =============================================================================
// TESTS
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::ActivityLogEntry;

    #[test]
    fn test_empty_timeline() {
        let project = FFXProject::new("/tmp/test_project");
        let viz = compute_timeline_visualization(&project);
        assert_eq!(viz.summary.total_activities, 0);
    }

    #[test]
    fn test_heatmap_dimensions() {
        let project = FFXProject::new("/tmp/test_project");
        let heatmap = compute_activity_heatmap(&project);
        assert_eq!(heatmap.data.len(), 7); // 7 days
        assert_eq!(heatmap.data[0].len(), 24); // 24 hours
    }

    #[test]
    fn equal_utc_bins_choose_earliest_even_across_a_year_boundary() {
        let mut project = FFXProject::new("/tmp/test_project");
        for (id, timestamp) in [
            ("b", "9999-12-31T23:00:00-05:00"),
            ("a", "2024-01-01T02:30:00Z"),
        ] {
            project.activity_log.push(ActivityLogEntry {
                id: id.into(),
                timestamp: timestamp.into(),
                user: id.into(),
                category: "test".into(),
                action: id.into(),
                description: String::new(),
                file_path: None,
                details: None,
            });
        }
        let viz = compute_timeline_visualization(&project);
        assert_eq!(viz.summary.most_active_hour, 2);
        assert_eq!(viz.summary.most_active_day, "2024-01-01");
        assert_eq!(viz.daily_chart[0].date, "2024-01-01");
        assert_eq!(viz.peak_periods.len(), 2);
        assert_eq!(viz.peak_periods[0].start_time, "2024-01-01T02:30:00+00:00");
        assert_eq!(viz.user_activity[0].user, "a");
        assert_eq!(viz.type_distribution[0].activity_type, "a");
    }

    #[test]
    fn offsets_and_fractions_share_utc_bins_and_preserve_raw_times() {
        let mut p = FFXProject::new("/tmp/test_project");
        for (id, ts) in [
            ("bad", "undated"),
            ("later", "2024-11-03T01:00:00.0000002-05:00"),
            ("earlier", "2024-11-03T06:00:00.0000001Z"),
            ("tie", "2024-11-03T06:00:00.0000001Z"),
        ] {
            p.activity_log.push(ActivityLogEntry {
                id: id.into(),
                timestamp: ts.into(),
                user: "u".into(),
                category: "test".into(),
                action: id.into(),
                description: String::new(),
                file_path: None,
                details: None,
            });
        }
        let e = export_timeline(&p, "tester".into());
        assert_eq!(
            e.activities
                .iter()
                .map(|a| a.activity_type.as_str())
                .collect::<Vec<_>>(),
            ["earlier", "tie", "later", "bad"]
        );
        assert!(e.statistics.total_duration_hours > 0.0);
        let viz = compute_timeline_visualization(&p);
        assert_eq!(viz.peak_periods.len(), 1);
        assert_eq!(viz.peak_periods[0].activity_count, 3);
        assert_eq!(
            viz.user_activity[0].first_activity,
            p.activity_log[2].timestamp
        );
        assert_eq!(
            viz.user_activity[0].last_activity,
            p.activity_log[1].timestamp
        );
    }
}
