(HOLD_RESUME_TEST.nc)
(CortexOS / GRBL hold-resume candidate test)
(No spindle. No Z motion. X axis only. Relative mode.)
(Longer low-speed moves provide time to inject feed hold and cycle start.)
(Use only after emergency stop, work area, tool, and limits are confirmed.)

G21
G94
M5
G91
G4 P0.5
G1 X10.000 F60
G4 P0.5
G1 X-10.000 F60
G4 P0.5
G90
M5
M2
