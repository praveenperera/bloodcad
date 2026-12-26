# gmsh 4.12.1 makes meshes and CalculiX 2.21 solves them. Ubuntu never changes these two in 24.04, and the versions say so if it does
FROM ubuntu:24.04@sha256:541f4bc68ba6724c7bbf055e3f8e9fd1be134f690a5521a22e7904249ed82f09
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    gmsh=4.12.1+ds1-1.1build2 calculix-ccx=2.21-1 \
    && rm -rf /var/lib/apt/lists/*
USER ubuntu
ENV HOME=/tmp
WORKDIR /tmp
# a missing library then stops the build, not the first case
RUN gmsh --version && ccx -v | grep "Version 2.21"
