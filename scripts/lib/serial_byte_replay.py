"""Byte/line correspondence for the explicit serial-byte diagnostic only."""
import base64
import json
from pathlib import Path
from timing_calibration import require


def replay(folder):
    folder=Path(folder)
    summary=json.loads((folder/'byte-capture.json').read_text(encoding='utf-8-sig'))
    require(summary['protocol']=='serial-byte-diagnostic-v1' and summary['diagnostic_only'] is True,
            'explicit byte diagnostic summary required')
    pending=bytearray();offset=chunks=lines=tails=0
    for text in (folder/'serial.jsonl').read_text(encoding='utf-8-sig').splitlines():
        row=json.loads(text)
        if row['phase']=='rx-bytes':
            require(row['encoding']=='base64' and row['endpoint']=='app','wrong byte record encoding/endpoint')
            data=base64.b64decode(row['text'],validate=True)
            require(type(row['offset']) is int and row['offset']==offset and type(row['count']) is int
                    and row['count']==len(data) and 0<len(data)<=512,'raw byte count/order mismatch')
            offset+=len(data);chunks+=1;pending.extend(data)
            require(offset<=1048576 and len(pending)<=65536,'byte capture limit exceeded')
        elif row['phase']=='rx-line':
            end=pending.find(b'\n')
            require(end>=0 and bytes(pending[:end]).decode('iso-8859-1')==row['text'],
                    'decoded line differs from captured bytes')
            del pending[:end+1];lines+=1
        elif row['phase']=='startup-tail':
            require(bytes(pending).decode('iso-8859-1')==row['text'],'startup tail differs from captured bytes')
            pending.clear();tails+=1
    require(chunks>0 and offset==summary['bytes'] and chunks==summary['chunks']
            and len(pending)==summary['pending_bytes'],'byte capture summary differs from raw records')
    return dict(protocol=summary['protocol'],bytes=offset,chunks=chunks,lines=lines,startup_tails=tails,
        pending_bytes=len(pending),raw_byte_line_correspondence_verified=True,diagnostic_only=True,
        original_ReadLine_used=False,UART_or_USB_wire_captured=False,
        full_resource_accepted=False,timing_performance_accepted=False,root_cause_established=False)
