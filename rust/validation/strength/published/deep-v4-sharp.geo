Box(1) = {0, 0, 0, 120, 32, 8};
Point(101) = {41.3431, -1, -1}; Point(102) = {78.6569, -1, -1}; Point(103) = {60, 17.6569, -1};
Line(201) = {101, 102}; Line(202) = {102, 103}; Line(203) = {103, 101};
Curve Loop(301) = {201, 202, 203}; Plane Surface(301) = {301};
Extrude {0, 0, 10} { Surface{301}; }
BooleanDifference { Volume{1}; Delete; }{ Volume{2}; Delete; }
