use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mosaic_abi::OsError;

use crate::manifest::{CapInstruction, MAX_EXECUTION_STEPS};
use crate::registry::{CapLifecycle, CapabilityRegistry};

pub trait CapabilityHost {
    fn read_clock_ticks(&mut self) -> u64;
    fn start_timer(&mut self, ticks: u64);
    fn send_notification(&mut self, message: &str);
    fn inspect_sysinfo(&mut self) -> String;
}

#[derive(Clone, Debug)]
pub struct ExecutionReport {
    pub steps_executed: usize,
    pub outputs: Vec<String>,
}

/// Restricted declarative interpreter.
/// Enforces:
/// - Capability exists and is Enabled
/// - Step count <= MAX_EXECUTION_STEPS
/// - Each instruction is in the manifest's `allowed_operations`
/// - Required permission is currently granted in PermissionManager
pub fn execute_capability(
    reg: &mut CapabilityRegistry,
    id: &str,
    host: &mut dyn CapabilityHost,
    max_steps_override: Option<usize>,
) -> Result<ExecutionReport, OsError> {
    let (lifecycle, program, allowed_ops) = {
        let cap = reg.inspect(id).ok_or(OsError::NotFound)?;
        (
            cap.lifecycle,
            cap.manifest.program.clone(),
            cap.manifest.allowed_operations.clone(),
        )
    };

    if lifecycle != CapLifecycle::Enabled {
        return Err(OsError::PermissionDenied);
    }

    let step_limit = max_steps_override
        .unwrap_or(MAX_EXECUTION_STEPS)
        .min(MAX_EXECUTION_STEPS);
    let mut outputs = Vec::new();
    let mut steps = 0usize;

    for instr in &program {
        if steps >= step_limit {
            return Err(OsError::QueueFull);
        }
        steps += 1;

        if !allowed_ops.contains(&instr.op_kind()) {
            if let Some(cap) = reg.inspect_mut(id) {
                cap.denied_count += 1;
            }
            return Err(OsError::PermissionDenied);
        }

        let req_perm = instr.required_permission();
        if let Err(e) = reg.check_cap_permission(id, req_perm) {
            if let Some(cap) = reg.inspect_mut(id) {
                cap.denied_count += 1;
            }
            return Err(e);
        }

        match instr {
            CapInstruction::ReadClock => {
                let ticks = host.read_clock_ticks();
                outputs.push(format!("clock_ticks={}", ticks));
            }
            CapInstruction::StartTimer { ticks } => {
                host.start_timer(*ticks);
                outputs.push(format!("timer_started={}", ticks));
            }
            CapInstruction::SendNotification(msg) => {
                host.send_notification(msg);
                outputs.push(format!("notified={}", msg));
            }
            CapInstruction::InspectSysInfo => {
                let info = host.inspect_sysinfo();
                outputs.push(format!("sysinfo={}", info));
            }
        }
    }

    if let Some(cap) = reg.inspect_mut(id) {
        cap.run_count += 1;
    }

    Ok(ExecutionReport {
        steps_executed: steps,
        outputs,
    })
}
