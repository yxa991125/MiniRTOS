"""Exact, conditional physical N22 bounds; never a local-instrument attestation."""
import argparse
from fractions import Fraction
import json
from pathlib import Path

from timing_nts_lse_hil import IMAGE, ROOT, c, coverage, exact, integer, rational, evaluate_nts_lse_bracket

HIL_PATHS = dict(zip(('normal','errors','pressure','cts'), (ROOT/'runs/mpu-lse-load-hil'/p/'frozen-metrics.json'
    for p in ('20261201-220113-fa66f4','20261201-220511-8792ac','20261201-220911-7f48d8','20261201-221710-8102b9'))))


def preview(value, limit=None, *, round_down=False):
    value = exact(value)
    c.require(value >= 0, 'negative evidence value')
    sign = 1 if round_down else -1
    scaled = sign*(sign*value.numerator*1_000_000//value.denominator)
    result = dict(rational(value),**{'floor' if round_down else 'ceil':sign*(sign*value.numerator//value.denominator),
                  'decimal_down' if round_down else 'decimal_up':f'{scaled//1_000_000}.{scaled%1_000_000:06d}'})
    if limit is not None:
        result.update(limit_us=limit,within_limit=value <= limit)
    return result


def evaluate(calibration, static, loads, *, transfer_lse_ppm=500, capture_endpoint_error_ticks=4):
    drift = Fraction(integer(transfer_lse_ppm),1_000_000)
    endpoint = integer(capture_endpoint_error_ticks)
    c.require(drift < 1 and set(loads) == set(HIL_PATHS), 'transfer error/four formal loads required')
    c.require(calibration['firmware_sha256'] == static['firmware_sha256'] == IMAGE, 'firmware SHA mismatch')
    evidence = calibration['evidence']
    verified = evaluate_nts_lse_bracket(**evidence,capture_endpoint_error_ticks=calibration['capture_endpoint_error_ticks'],
                                      in_run_lse_ppm=calibration['in_run_lse_ppm'])
    c.require(calibration == verified or calibration == dict(verified,normal_app_restored=True), 'calibration summary differs from evidence')
    c.require(static['protocol'] == 'n22-svc-unwrapped-v1' and all(v is True for v in static['no_fp_or_control_writes'].values()),
              'static basic-frame proof missing')
    own,tim5,uart1,uart2,both,total,cfg64 = (integer(static[k],1) for k in ('unwrapped_self_cycles','tim5_single_irq_cycles',
        'usart2_single_iter_cycles','usart2_two_iter_cycles','usart2_both_edges_cycles',
        'unwrapped_with_physical_prio0_cycles','usart2_cfg_64iter_cycles'))
    c.require(both == uart1+uart2 and total == own+tim5+both and cfg64 >= uart2 >= uart1, 'static cost composition mismatch')
    lse_cal = exact(verified['f_lse_low_cal_hz'])
    lse_hil = lse_cal*(1-drift)
    output = {}
    limits = dict(mask_upper_us=100,svc_own_upper_us=100,svc_with_physical_prio0_upper_us=100,ready_responded_max_us=20_000)
    for name,load in loads.items():
        _,raw = coverage(load)
        c.require(load['metrics_readout_verified'] is True and raw['minimum_interval_ticks'] > endpoint, 'invalid HIL readout')
        floor = Fraction(raw['minimum_interval_ticks']-endpoint,8)*lse_hil
        mask = max(integer(r['largest']['cycles']) for r in load['mask'])
        deferred = integer(load['svc_deferred_observation']['maximum_cycles'],1)
        c.require(uart2*115200 < floor*10, 'two-byte UART service exceeds one frame')
        c.require((own+tim5+uart2)*115200 < floor*10, 'single unwrapped edge exceeds one UART frame')
        c.require((deferred+total)*115200 < floor*20, 'full SVC span exceeds two UART frames')
        c.require(deferred+total < raw['minimum_interval_ticks']-endpoint, 'multiple TIM5 arrivals could fit full SVC span')
        ready = max(integer(r['responded']['maximum']) for r in load['ready']['tasks'])
        values = dict(mask_upper_us=(mask+1)*1_000_000/floor,svc_own_upper_us=(deferred+own)*1_000_000/floor,
            svc_with_physical_prio0_upper_us=(deferred+total)*1_000_000/floor,ready_responded_max_us=ready*84*1_000_000/floor)
        output[name] = dict(frequency_floor_hz=preview(floor,round_down=True),**{k:preview(v,limits[k]) for k,v in values.items()},
            mask_max_cycles=mask,svc_deferred_max=deferred,ready_max_ticks=ready,
            usart2_cfg_64iter_cycles=cfg64,usart2_cfg_64iter_upper_us=preview(cfg64*1_000_000/floor),
            zero_switch_maximum_cycles=integer(load['svc_envelope_witness']['zero_switch_maximum_cycles']))
    worst = {k:preview(max(Fraction(row[k]['numerator'],row[k]['denominator']) for row in output.values()),limit) for k,limit in limits.items()}
    return dict(protocol='n22-physical-evidence-v1',firmware_sha256=IMAGE,loads=output,worst_case=worst,
        f_lse_low_cal_hz=preview(lse_cal,round_down=True),f_lse_low_hil_hz=preview(lse_hil,round_down=True),transfer_lse_ppm=transfer_lse_ppm,
        capture_endpoint_error_ticks=endpoint,unwrapped_self_cycles=own,unwrapped_with_physical_prio0_cycles=total,
        tim5_single_irq_cycles=tim5,usart2_single_iter_cycles=uart1,usart2_two_iter_cycles=uart2,
        usart2_both_edges_cycles=both,usart2_cfg_64iter_cycles=cfg64,traceability_kind=verified['traceability_kind'],
        local_calibrated_instrument_used=False,nts_multi_operator_verified=True,
        reference_error_independently_verified=False,crystal_stability_is_assumption=True,
        zero_switch_caller_envelope_note='zero_switch_maximum_cycles includes Thread-mode SysTick and same-task PendSV preemption outside SVCall; zero task switches does not imply IRQ absence. It is not the SVC own-processing bound.',
        svc_own_scope='Deferred observation includes IRQ time within its endpoints; own bound excludes priority-0 IRQs in unwrapped edges (N22 section 8.3).',
        physical_preemption_scope='Two separated unwrapped edges: one TIM5 plus two-byte and one-byte USART2 entries (at most three RX bytes). Each edge is shorter than one UART frame; the full SVC span is shorter than two frames and one TIM5 interval. Never substitutes the 64-iteration CFG bound.',
        conditional_limits_met=all(v['within_limit'] for v in worst.values()),timing_performance_accepted=False,complete_goal=False)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--calibration',type=Path,required=True)
    parser.add_argument('--static-bound',type=Path,required=True)
    parser.add_argument('--output',type=Path,required=True)
    parser.add_argument('--transfer-lse-ppm',type=int,default=500)
    parser.add_argument('--capture-endpoint-error-ticks',type=int,default=4)
    for name,path in HIL_PATHS.items():
        parser.add_argument('--'+name,type=Path,default=path)
    args = parser.parse_args()
    read = lambda path: json.loads(path.read_text(encoding='utf-8'))
    report = evaluate(read(args.calibration),read(args.static_bound),{k:read(getattr(args,k)) for k in HIL_PATHS},
        transfer_lse_ppm=args.transfer_lse_ppm,capture_endpoint_error_ticks=args.capture_endpoint_error_ticks)
    args.output.write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8')


if __name__ == '__main__':
    main()
