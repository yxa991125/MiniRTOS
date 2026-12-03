#![forbid(unsafe_code)]
pub fn reports_success(case:&str)->bool{
    matches!(case,"core"|"rpc"|"rpc-identity"|"rpc-deadline"|"rpc-wrap"|"rpc-accept"|"rpc-submit"|"sender"|"uart"|"uart-wrap"|"queue-wrap"|"wait-wrap"|"uart-multi"|"output"|"health"|"rx-stats"|"health-worker"|"tx-worker"|"sender-worker"|"rx-worker"|"command-worker"|"boot-pending"|"boot-rollback"|"protected-startup"|"fp-context"|"reference-app")
}
