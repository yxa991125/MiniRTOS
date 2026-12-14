//! Compile-time task isolation contract.

use crate::domain::{CreateError, TaskPrivilege};

pub trait IsolationPolicy {
    const HARDWARE_ISOLATION: bool;

    fn validate_privilege(privilege: TaskPrivilege) -> Result<(), CreateError>;
    /// Switch to a privilege already validated at task creation.
    fn activate(privilege: TaskPrivilege);
    fn is_unprivileged_thread() -> bool;
}

pub struct TrustedPolicy;

impl IsolationPolicy for TrustedPolicy {
    const HARDWARE_ISOLATION: bool = false;

    #[inline(always)]
    fn validate_privilege(privilege: TaskPrivilege) -> Result<(), CreateError> {
        match privilege {
            TaskPrivilege::Trusted => Ok(()),
            TaskPrivilege::Protected(_) => Err(CreateError::UnsupportedProtection),
        }
    }

    #[inline(always)]
    fn activate(_: TaskPrivilege) {}

    #[inline(always)]
    fn is_unprivileged_thread() -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Domain;

    #[test]
    fn trusted_policy_rejects_protection_instead_of_downgrading() {
        assert_eq!(size_of::<TrustedPolicy>(), 0);
        assert!(!TrustedPolicy::HARDWARE_ISOLATION);
        assert_eq!(
            TrustedPolicy::validate_privilege(TaskPrivilege::Trusted),
            Ok(())
        );
        TrustedPolicy::activate(TaskPrivilege::Trusted);
        assert!(!TrustedPolicy::is_unprivileged_thread());
        assert_eq!(
            TrustedPolicy::validate_privilege(TaskPrivilege::Protected(
                Domain::from_arena(0, 4096, 1024).unwrap()
            )),
            Err(CreateError::UnsupportedProtection)
        );
    }
}
