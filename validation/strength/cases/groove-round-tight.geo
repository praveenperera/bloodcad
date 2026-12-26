Box(1) = {0, 0, 0, 40, 8, 5};
Box(2) = {15, -1, 3, 2, 10, 3};
Cylinder(3) = {16, -1, 3, 0, 10, 0, 1};
BooleanDifference { Volume{1}; Delete; }{ Volume{2:3}; Delete; }
