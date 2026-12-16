#!/usr/bin/env python3
"""Writes test-robot.step: a made-up robot as a CAD tool exports one (nobody's design).

Y up and millimetres, as SolidWorks writes: forward is +X, left is -Z. An assembly "Test Robot" holding
  - "Chassis": 800 x 200 x 700 mm (x, y, z), from (-400, 0, -350): its floor at y = 0, centred on x and z;
  - "Helios Case" (twice, an assembly of "Case Shell" 31 x 45 x 60 mm, its 31 mm depth along the lens): the
    front one on the chassis top at the front edge, looking forward, box x 369..400, y 200..245, z -30..30; the
    left one inside the left side, turned to look left (-Z), box x -30..30, y 80..125, z -350..-319;
  - "SHCS 10-32" screws (5 x 5 x 20 mm), too small to keep.
The robot's box is x -400..400, y 0..245 (the front case's top), z -350..350: with Y up and X forward its floor
is y = 0 and its middle is over the origin. Needs OCP (cadquery-ocp). Run: python3 make-step.py
"""
from OCP.BRepPrimAPI import BRepPrimAPI_MakeBox
from OCP.gp import gp_Ax1, gp_Dir, gp_Pnt, gp_Trsf, gp_Vec
from OCP.TopLoc import TopLoc_Location
from OCP.TDocStd import TDocStd_Document
from OCP.TCollection import TCollection_ExtendedString
from OCP.XCAFDoc import XCAFDoc_DocumentTool
from OCP.TDataStd import TDataStd_Name
from OCP.STEPCAFControl import STEPCAFControl_Writer
from OCP.STEPControl import STEPControl_AsIs
from OCP.IFSelect import IFSelect_RetDone


def box(sx, sy, sz):
    return BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), sx, sy, sz).Shape()


def at(x, y, z, turn_y_deg=0.0):
    t = gp_Trsf()
    t.SetTranslation(gp_Vec(x, y, z))
    if turn_y_deg:
        r = gp_Trsf()
        r.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 1, 0)), turn_y_deg * 3.141592653589793 / 180)
        t = t.Multiplied(r)
    return TopLoc_Location(t)


doc = TDocStd_Document(TCollection_ExtendedString("MDTV-XCAF"))
tool = XCAFDoc_DocumentTool.ShapeTool_s(doc.Main())


def named(label, name):
    TDataStd_Name.Set_s(label, TCollection_ExtendedString(name))
    return label


robot = named(tool.NewShape(), "Test Robot")
chassis = named(tool.AddShape(box(800, 200, 700), False), "Chassis")
shell = named(tool.AddShape(box(31, 45, 60), False), "Case Shell")
case = named(tool.NewShape(), "Helios Case")
tool.AddComponent(case, shell, TopLoc_Location())
screw = named(tool.AddShape(box(5, 5, 20), False), "SHCS 10-32")

tool.AddComponent(robot, chassis, at(-400, 0, -350))
tool.AddComponent(robot, case, at(369, 200, -30))
# Turned +90 degrees about Y, (x, y, z) -> (z, y, -x): the depth now runs along -Z, outward on the left.
tool.AddComponent(robot, case, at(-30, 80, -319, 90.0))
tool.AddComponent(robot, screw, at(0, 200, 0))
tool.AddComponent(robot, screw, at(100, 200, 0))
tool.UpdateAssemblies()

writer = STEPCAFControl_Writer()
writer.SetNameMode(True)
writer.Transfer(doc, STEPControl_AsIs)
assert writer.Write("test-robot.step") == IFSelect_RetDone
