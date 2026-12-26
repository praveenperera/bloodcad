Box(1) = {0, 0, 0, 120, 32, 8};
Box(2) = {59, -1, -1, 2, 16, 10};
Cylinder(3) = {60, 15, -1, 0, 0, 10, 1};
BooleanDifference { Volume{1}; Delete; }{ Volume{2:3}; Delete; }
