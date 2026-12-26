Box(1) = {0, 0, 0, 120, 32, 8};
Box(2) = {56, -1, -1, 8, 13, 10};
Cylinder(3) = {60, 12, -1, 0, 0, 10, 4};
BooleanDifference { Volume{1}; Delete; }{ Volume{2:3}; Delete; }
