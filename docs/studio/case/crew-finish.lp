Minimize
 finish_time: finish
Subject To
 wiring: wire_ben + wire_ada = 1
 plumbing: pipe_ben + pipe_ada = 1
 ben: wire_ben + pipe_ben <= 1
 ada: wire_ada + pipe_ada <= 1
 wiring_done: finish - 9 wire_ben - wire_ada >= 0
 plumbing_done: finish - 6 pipe_ben - pipe_ada >= 0
Binary
 wire_ben pipe_ben wire_ada pipe_ada
End
