//! Excel reports made in the background (FR-REP-01..07).

pub mod excel;
pub mod job;
pub mod params;
pub mod service;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportType {
    AccessPoint,
    District,
    Moscow,
    Usage,
}

impl ReportType {
    pub const ALL: [Self; 4] = [Self::AccessPoint, Self::District, Self::Moscow, Self::Usage];

    /// The name stored in the database and sent by the forms.
    pub fn name(self) -> &'static str {
        match self {
            Self::AccessPoint => "ACCESS_POINT",
            Self::District => "DISTRICT",
            Self::Moscow => "MOSCOW",
            Self::Usage => "USAGE",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::AccessPoint => "Карточка точки доступа",
            Self::District => "Точки округа или района",
            Self::Moscow => "Сводный отчёт по Москве",
            Self::Usage => "Использование системы",
        }
    }

    pub fn admin_only(self) -> bool {
        self == Self::Usage
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportStatus {
    Pending,
    Running,
    Done,
    Failed,
}

impl ReportStatus {
    const ALL: [Self; 4] = [Self::Pending, Self::Running, Self::Done, Self::Failed];

    /// The name stored in the database.
    pub fn name(self) -> &'static str {
        match self {
            Self::Pending => "PENDING",
            Self::Running => "RUNNING",
            Self::Done => "DONE",
            Self::Failed => "FAILED",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Pending => "В очереди",
            Self::Running => "Готовится",
            Self::Done => "Готов",
            Self::Failed => "Ошибка",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|status| status.name() == name)
    }
}
