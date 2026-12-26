Box(1) = {0, 0, 0, 40, 20, 5};
Box(2) = {18, 0, 0, 4, 20, 50};
Box(3) = {15, 0, 5, 3, 20, 3};
Cylinder(4) = {15, -1, 8, 0, 22, 0, 3};
BooleanDifference { Volume{3}; Delete; }{ Volume{4}; Delete; }
Box(5) = {22, 0, 5, 3, 20, 3};
Cylinder(6) = {25, -1, 8, 0, 22, 0, 3};
BooleanDifference { Volume{5}; Delete; }{ Volume{6}; Delete; }
BooleanUnion { Volume{1}; Delete; }{ Volume{2:3,5}; Delete; }
