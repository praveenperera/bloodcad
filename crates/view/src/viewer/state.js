  // What the page computes without a screen, so that a test can run it by itself. Nothing in here touches the document
  var FCAD = (function () {
    "use strict";

    var AXES = "xyz";

    function clamp(value, low, high) {
      return Math.max(low, Math.min(high, value));
    }

    // ---- the state behind the # of an address

    function decoded(text) {
      // a stray % is no reason to lose the rest
      try { return decodeURIComponent(text); } catch (e) { return text; }
    }

    // names go apart at the commas between them first, so an encoded comma inside of one stays in it
    function namesOf(text) {
      return text.split(",").filter(function (own) { return own !== ""; }).map(decoded);
    }

    function numberOf(text) {
      return Number.isFinite(Number(text)) && /^[+-]?(\d+\.?\d*|\.\d+)$/.test(text) ? Number(text) : null;
    }

    var LOOKS = ["iso", "front", "back", "left", "right", "top", "bottom"];

    function readHash(hash) {
      var out = {};
      hash.replace(/^#/, "").split("&").forEach(function (pair) {
        var cut = pair.indexOf("=");
        if (cut < 0) return;
        var key = decoded(pair.slice(0, cut)).toLowerCase(), text = pair.slice(cut + 1);
        if (key === "hide" || key === "ghost") {
          var names = namesOf(text);
          if (names.length) out[key] = (out[key] || []).concat(names);
        } else if (key === "view") {
          namesOf(text).forEach(function (own) {
            own = own.trim().toLowerCase();
            var plate = /^plate(?:-(\d+))?$/.exec(own);
            if (own === "assembled") out.mode = "assembled";
            else if (plate) {
              out.mode = "plate";
              if (plate[1]) out.plate = Number(plate[1]);
            } else if (LOOKS.indexOf(own) >= 0) out.look = own;
          });
        } else if (key === "cut") {
          var parts = /^([+-]?)([xyz])(?::(.+))?$/.exec(decoded(text).trim().toLowerCase());
          if (!parts) return;
          // unsigned cuts in old links are coordinates in millimeters
          if (!parts[1] && parts[3] && !parts[3].endsWith("%")) {
            var position = numberOf(parts[3].replace(/mm$/, ""));
            if (position !== null) out.cut = { axis: AXES.indexOf(parts[2]), at: position };
            return;
          }
          var share = parts[3] === undefined ? 50 : numberOf(parts[3].replace(/%$/, ""));
          if (share === null) return;
          out.cut = {
            axis: AXES.indexOf(parts[2]),
            // the side that stays. Without one it is the side behind the plane, as somebody sees it
            keeps: parts[1] || null,
            percent: clamp(share, 0, 100)
          };
        } else if (key === "explode") {
          var value = decoded(text);
          var percent = numberOf(value.replace(/%$/, ""));
          if (percent !== null && percent >= 0) {
            out.explode = !value.endsWith("%") && percent <= 1 ? percent * 100 : Math.min(percent, 100);
          }
        } else if (key === "up") {
          if (text === "y" || text === "z") out.up = text;
        } else if (key === "track") {
          var track = /^(\d+)(?::(.+))?$/.exec(decoded(text));
          var at = track && track[2] !== undefined ? numberOf(track[2]) : 0;
          if (track && Number(track[1]) > 0 && at !== null) {
            out.track = { number: Number(track[1]), percent: clamp(at, 0, 100) };
          }
        }
      });
      return out;
    }

    function short(number) {
      return String(Math.round(number * 10) / 10);
    }

    // the shortest text that `readHash` reads back. What is as it always starts stays out
    function writeHash(own) {
      var out = [];
      var view = [];
      if (own.mode === "plate") view.push(own.plate ? "plate-" + own.plate : "plate");
      if (own.look && own.look !== "iso") view.push(own.look);
      if (view.length) out.push("view=" + view.join(","));
      if (own.up === "y") out.push("up=y");
      if (own.cut) {
        var position = own.cut.at === undefined ? short(own.cut.percent) + (own.cut.keeps ? "" : "%") : own.cut.at + "mm";
        out.push("cut=" + (own.cut.keeps || "") + AXES[own.cut.axis] + ":" + position);
      }
      if (own.explode > 0) out.push("explode=" + short(own.explode) + "%");
      if (own.track) out.push("track=" + own.track.number + ":" + short(own.track.percent));
      ["hide", "ghost"].forEach(function (key) {
        if (own[key] && own[key].length) out.push(key + "=" + own[key].map(encodeURIComponent).join(","));
      });
      return out.length ? "#" + out.join("&") : "";
    }

    // ---- places as WebGL has them, by columns

    function identity() {
      return [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
    }

    function shift(by) {
      var out = identity();
      out[12] = by[0]; out[13] = by[1]; out[14] = by[2];
      return out;
    }

    // `next` after `first`
    function then(first, next) {
      var out = new Array(16);
      for (var column = 0; column < 4; column++) {
        for (var row = 0; row < 4; row++) {
          var sum = 0;
          for (var k = 0; k < 4; k++) sum += next[k * 4 + row] * first[column * 4 + k];
          out[column * 4 + row] = sum;
        }
      }
      return out;
    }

    function pointAt(mat, p) {
      return [0, 1, 2].map(function (row) {
        return mat[row] * p[0] + mat[4 + row] * p[1] + mat[8 + row] * p[2] + mat[12 + row];
      });
    }

    // counterclockwise as seen from the tip of the axis
    function turn(through, axis, degrees) {
      var angle = degrees * Math.PI / 180;
      var c = Math.cos(angle), s = Math.sin(angle), t = 1 - c;
      var x = axis[0], y = axis[1], z = axis[2];
      var out = [
        t * x * x + c, t * x * y + s * z, t * x * z - s * y, 0,
        t * x * y - s * z, t * y * y + c, t * y * z + s * x, 0,
        t * x * z + s * y, t * y * z - s * x, t * z * z + c, 0,
        0, 0, 0, 1
      ];
      var moved = pointAt(out, through);
      for (var i = 0; i < 3; i++) out[12 + i] = through[i] - moved[i];
      return out;
    }

    function scaled(v, by) {
      return [v[0] * by, v[1] * by, v[2] * by];
    }

    function unit(v) {
      return scaled(v, 1 / (Math.hypot(v[0], v[1], v[2]) || 1));
    }

    // between two places that lie close to each other: the middle goes straight, and the rest turns around it
    function between(one, other, share, middle) {
      var column = function (at) {
        return [0, 1, 2].map(function (i) {
          return one[at + i] + (other[at + i] - one[at + i]) * share;
        });
      };
      var x = unit(column(0)), y = column(4);
      var along = x[0] * y[0] + x[1] * y[1] + x[2] * y[2];
      y = unit([y[0] - along * x[0], y[1] - along * x[1], y[2] - along * x[2]]);
      var z = [x[1] * y[2] - x[2] * y[1], x[2] * y[0] - x[0] * y[2], x[0] * y[1] - x[1] * y[0]];
      var out = [x[0], x[1], x[2], 0, y[0], y[1], y[2], 0, z[0], z[1], z[2], 0, 0, 0, 0, 1];
      var from = pointAt(one, middle), to = pointAt(other, middle), here = pointAt(out, middle);
      for (var i = 0; i < 3; i++) out[12 + i] = from[i] + (to[i] - from[i]) * share - here[i];
      return out;
    }

    // ---- tracks

    // the end of the time of a track: 1 for a motion, and the count of its steps for an assembly
    function lengthOf(track) {
      return track.kind === "assembly" ? track.steps.length : 1;
    }

    // the time at which everything is where the assembled view has it, or null if a motion never gets there
    function homeOf(track) {
      if (track.kind === "assembly") return track.steps.length;
      // a drive that goes nowhere is always where it starts
      if (track.to === track.from) return track.from === 0 ? 0 : null;
      var share = -track.from / (track.to - track.from);
      return share >= 0 && share <= 1 ? share : null;
    }

    // where the drive of a motion is
    function driveAt(track, time) {
      return track.from + (track.to - track.from) * time;
    }

    // a drive that ends where it began goes on, and any other one comes back
    function goesAround(track) {
      var turns = Math.abs(track.to - track.from) / 360;
      return track.kind === "motion" && track.unit === "deg" && turns > 0 && Math.abs(turns - Math.round(turns)) < 1e-9;
    }

    function moverAt(mover, value) {
      if (mover.moves) {
        return mover.moves.reduce(function (sum, own) {
          var next = own.turn
            ? turn(own.turn.through, own.turn.axis, own.turn.ratio * value)
            : shift(scaled(own.slide.along, own.slide.ratio * value));
          return then(sum, next);
        }, identity());
      }
      var places = mover.path.places;
      if (places.length < 2) return places.length ? places[0].mat : identity();
      var isDown = places[places.length - 1].at < places[0].at;
      var next = 1;
      while (next < places.length - 1 && (isDown ? places[next].at > value : places[next].at < value)) next++;
      var one = places[next - 1], other = places[next];
      // two places at one value have nothing between them
      var span = other.at - one.at;
      var share = span === 0 ? 0 : clamp((value - one.at) / span, 0, 1);
      return between(one.mat, other.mat, share, mover.path.middle);
    }

    // how far a part of a step still has to go. Those that wait longer stand farther out along the same way, so that they show apart
    function leftAt(step, index, time) {
      var waits = Math.max(0, index - time);
      return step.distance * (clamp(index + 1 - time, 0, 1) + 0.6 * waits);
    }

    // the place of each part that a track moves, on top of the one that it has in the assembled view
    function placesAt(track, time) {
      var out = {};
      if (track.kind === "assembly") {
        track.steps.forEach(function (step, index) {
          var mat = shift(scaled(step.toward, -leftAt(step, index, time)));
          step.parts.forEach(function (part) { out[part] = mat; });
        });
      } else {
        track.movers.forEach(function (mover) {
          var mat = moverAt(mover, driveAt(track, time));
          mover.parts.forEach(function (part) { out[part] = mat; });
        });
      }
      return out;
    }

    // what a person reads beside the slider
    function toldAt(track, time) {
      if (track.kind === "assembly") {
        var count = track.steps.length;
        if (time >= count) return "Assembled";
        var index = Math.floor(time);
        return "Step " + (index + 1) + "/" + count + " · " + track.steps[index].name;
      }
      var value = Math.round(driveAt(track, time) * 10) / 10 + 0;
      return value + (track.unit === "deg" ? "°" : " mm");
    }

    // the time a little later, and which way it goes on. An assembly ends once all parts are in
    function advance(track, time, way, seconds) {
      var end = lengthOf(track);
      var next = time + way * seconds / (track.kind === "assembly" ? 1.4 : 4);
      if (track.kind === "assembly") {
        return next >= end ? { time: end, way: 1, ends: true } : { time: next, way: 1, ends: false };
      }
      if (goesAround(track)) return { time: next - Math.floor(next), way: 1, ends: false };
      if (next > 1) return { time: Math.max(0, 2 - next), way: -1, ends: false };
      if (next < 0) return { time: Math.min(1, -next), way: 1, ends: false };
      return { time: next, way: way, ends: false };
    }

    // the box around a box in another place
    function movedBounds(b, mat) {
      var out = [Infinity, Infinity, Infinity, -Infinity, -Infinity, -Infinity];
      for (var corner = 0; corner < 8; corner++) {
        var p = pointAt(mat, [b[corner & 1 ? 3 : 0], b[corner & 2 ? 4 : 1], b[corner & 4 ? 5 : 2]]);
        for (var i = 0; i < 3; i++) {
          out[i] = Math.min(out[i], p[i]);
          out[i + 3] = Math.max(out[i + 3], p[i]);
        }
      }
      return out;
    }

    // a direction as somebody has it who sees Z up, where Y is up instead
    function oriented(v, up) {
      return up === "y" ? [v[0], v[2], -v[1]] : v;
    }

    // the edges of triangles that only one of them has, two corners for each. Corners along a crease are there twice, so these are
    // the edges that a person would draw
    function creases(corners) {
      var seen = {};
      for (var t = 0; t < corners.length; t += 3) {
        for (var i = 0; i < 3; i++) {
          var a = corners[t + i], b = corners[t + (i + 1) % 3];
          var key = a < b ? a * 65536 + b : b * 65536 + a;
          seen[key] = (seen[key] || 0) + 1;
        }
      }
      var out = [];
      for (var key2 in seen) {
        if (seen[key2] === 1) out.push(Math.floor(key2 / 65536), key2 % 65536);
      }
      return out;
    }

    return {
      readHash: readHash, writeHash: writeHash,
      identity: identity, then: then, pointAt: pointAt, movedBounds: movedBounds, oriented: oriented,
      lengthOf: lengthOf, homeOf: homeOf, placesAt: placesAt, toldAt: toldAt, advance: advance,
      creases: creases
    };
  })();
