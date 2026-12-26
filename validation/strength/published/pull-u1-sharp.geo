Box(1) = {0, 0, 0, 92, 25, 4};
Box(2) = {45, -1, -1, 2, 6, 6};
Box(3) = {45, 20, -1, 2, 6, 6};
BooleanDifference { Volume{1}; Delete; }{ Volume{2:3}; Delete; }
