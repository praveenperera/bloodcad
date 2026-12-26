Box(1) = {0, 0, 0, 10, 6, 90};
Cylinder(2) = {-1, 0, 45, 12, 0, 0, 2};
BooleanDifference { Volume{1}; Delete; }{ Volume{2}; Delete; }
