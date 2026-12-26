Box(1) = {0, 0, 0, 120, 32, 8};
Box(2) = {58, -1, -1, 4, 15, 10};
Cylinder(3) = {60, 14, -1, 0, 0, 10, 2};
BooleanDifference { Volume{1}; Delete; }{ Volume{2:3}; Delete; }
