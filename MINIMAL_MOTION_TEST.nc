(MINIMAL_MOTION_TEST.nc)
(CortexOS / GRBL first real motion test)
(No spindle. No Z motion. X axis only. Relative mode.)
(Use only after emergency stop, work area, tool, and limits are confirmed.)

G21
G94
M5
G91
G4 P0.5
G1 X1.000 F50
G4 P0.5
G1 X-1.000 F50
G4 P0.5
G90
M5
M2
