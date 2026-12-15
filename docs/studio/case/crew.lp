Minimize
 minutes: 9 wire_ben + 6 pipe_ben + wire_ada + pipe_ada
Subject To
 wiring: wire_ben + wire_ada = 1
 plumbing: pipe_ben + pipe_ada = 1
 ben: wire_ben + pipe_ben <= 1
 ada: wire_ada + pipe_ada <= 1
Binary
 wire_ben pipe_ben wire_ada pipe_ada
End
