Box(1) = {0, 0, 0, 91, 25, 4};
Box(2) = {45, -1, -1, 1, 6, 6};
Box(3) = {45, 20, -1, 1, 6, 6};
BooleanDifference { Volume{1}; Delete; }{ Volume{2:3}; Delete; }
