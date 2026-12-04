//! What each component is: its name, a line about it, its icon and the
//! height it wants.

use lucide_icons::Icon as LucideIcon;

use super::model::Comp;

pub struct Info {
    pub name: &'static str,
    pub about: &'static str,
    pub icon: LucideIcon,
    /// Height its content wants, in points (a frame adds its heading).
    pub natural: f32,
    /// Below this it is skipped.
    pub min: f32,
    /// Shows something without a live session.
    pub anytime: bool,
}

pub fn info(c: Comp) -> Info {
    use Comp::*;
    let i = |name, about, icon, natural, min, anytime| Info { name, about, icon, natural, min, anytime };
    match c {
        Stats => i("Stat strip", "Context, tokens, tools, files, errors and agents in one line", LucideIcon::Gauge, 22.0, 18.0, false),
        Plan => i("Plan", "Every step of the plan, the current one highlighted", LucideIcon::ListTodo, 110.0, 40.0, false),
        Activity => i("Activity", "Each tool call with how long it took, newest first", LucideIcon::Activity, 110.0, 24.0, false),
        WorkMix => i("Work mix", "Donut and legend: reading, editing, shell, web…", LucideIcon::ChartPie, 84.0, 50.0, false),
        KindBars => i("Kind bars", "The same mix as horizontal bars", LucideIcon::ChartBar, 80.0, 40.0, false),
        MixBar => i("Mix bar", "A thin bar coloured by the kinds of work", LucideIcon::Minus, 4.0, 3.0, false),
        Files => i("Files changed", "Files edited this turn and how often", LucideIcon::FilePen, 84.0, 30.0, false),
        Context => i("Context gauge", "How full the context window is", LucideIcon::CircleGauge, 60.0, 30.0, false),
        Limits => i("Plan usage", "5-hour and weekly limits with reset times", LucideIcon::Gauge, 64.0, 30.0, true),
        LimitsCompact => i("Plan usage (compact)", "The limits as two thin bars", LucideIcon::BatteryMedium, 34.0, 16.0, true),
        System => i("System", "CPU, memory and context with history", LucideIcon::Cpu, 84.0, 40.0, true),
        SystemMini => i("System (compact)", "CPU and memory sparklines", LucideIcon::Cpu, 34.0, 24.0, true),
        Agents => i("Subagents", "Running and finished subagents", LucideIcon::Bot, 90.0, 40.0, false),
        Sessions => i("Sessions", "Every Claude Code session; click one to open it", LucideIcon::Users, 80.0, 24.0, true),
        Pace => i("Pace", "Average tool time and the slowest call", LucideIcon::Timer, 16.0, 14.0, false),
        LastError => i("Last error", "The most recent failed tool call", LucideIcon::CircleX, 24.0, 18.0, false),
        Summary => i("Turn summary", "Duration, tools, files and errors of this turn", LucideIcon::ClipboardCheck, 40.0, 30.0, false),
        Progress => i("Progress", "The progress style, as a body component", LucideIcon::Flag, 44.0, 10.0, false),
        Today => i("Today", "Prompts, tool calls, tokens, cost and lines today", LucideIcon::CalendarDays, 44.0, 36.0, true),
        Week => i("This week", "The last seven days in numbers", LucideIcon::CalendarRange, 44.0, 36.0, true),
        DayBars => i("Daily activity", "Prompts per day for the last 30 days", LucideIcon::ChartColumn, 80.0, 40.0, true),
        Heatmap => i("Busy hours", "When you work with Claude, by weekday and hour", LucideIcon::LayoutGrid, 90.0, 56.0, true),
        Recent => i("Recent sessions", "The latest sessions by title", LucideIcon::History, 90.0, 24.0, true),
        Projects => i("Top projects", "Where your time went this month", LucideIcon::FolderOpen, 80.0, 24.0, true),
        Models => i("Models", "Output tokens by model this month", LucideIcon::Sparkles, 70.0, 24.0, true),
        Streak => i("Streak", "Days in a row with Claude", LucideIcon::Flame, 30.0, 24.0, true),
        NextReset => i("Next reset", "Countdown to the next limit reset", LucideIcon::Hourglass, 28.0, 20.0, true),
        Clock => i("Clock", "The time of day", LucideIcon::Clock, 40.0, 24.0, true),
        Buddy => i("Buddy", "Your character, big, saying what Claude is doing", LucideIcon::Smile, 120.0, 56.0, false),
        Squad => i("Squad", "Each subagent as a little character with its task", LucideIcon::Users, 90.0, 44.0, false),
        File => i("File", "One line: the file Claude is working on, and how often it changed", LucideIcon::FileCode, 20.0, 16.0, false),
        Now => i("Now", "One line: what Claude is doing this second, the last two calls fading after it", LucideIcon::Zap, 22.0, 18.0, false),
        Ask => i("Request", "What a waiting session asks for: the command, file or question", LucideIcon::ShieldAlert, 90.0, 40.0, false),
        Timeline => i("Timeline", "Tool calls over the last ten minutes, as bars in time", LucideIcon::ChartGantt, 56.0, 30.0, false),
        Errors => i("Errors", "The last few failed tool calls", LucideIcon::TriangleAlert, 60.0, 24.0, false),
        LimitForecast => i("Limit forecast", "When you'll hit the 5-hour limit at this pace", LucideIcon::TrendingUp, 44.0, 22.0, true),
        ContextForecast => i("Context forecast", "Roughly how many calls until auto-compact", LucideIcon::Layers, 44.0, 22.0, false),
        Git => i("Branch", "The git branch the session works on", LucideIcon::GitBranch, 22.0, 18.0, false),
        Waiting => i("Waiting on you", "Every session waiting for you, and for how long", LucideIcon::Hourglass, 60.0, 22.0, true),
        FocusTime => i("Focus time", "Time with Claude today, with a nudge to take a break", LucideIcon::Coffee, 44.0, 22.0, true),
    }
}
