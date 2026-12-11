// STEP to GLB through OpenCASCADE (LGPL-2.1 with its exception, linked dynamically from the system's own
// libraries): its XCAF reader keeps the assembly tree, the part names and colours; its mesher tessellates each
// part once; its glTF writer writes the tree with every placement. The STEP's own axes and millimetres come out as
// glTF axes and metres: which way is up and forward is the person's choice after (the robot frame step).
//
// Progress goes to the caller's callback as (step, percent). Cancelling is ending the process.
#include <BRepMesh_IncrementalMesh.hxx>
#include <IMeshTools_Parameters.hxx>
#include <Message_ProgressIndicator.hxx>
#include <Message_ProgressScope.hxx>
#include <RWGltf_CafWriter.hxx>
#include <RWMesh_CoordinateSystem.hxx>
#include <STEPCAFControl_Reader.hxx>
#include <TColStd_IndexedDataMapOfStringString.hxx>
#include <TDF_LabelSequence.hxx>
#include <TDocStd_Document.hxx>
#include <TopoDS_Shape.hxx>
#include <XCAFApp_Application.hxx>
#include <XCAFDoc_DocumentTool.hxx>
#include <XCAFDoc_ShapeTool.hxx>

#include <cstdio>
#include <cstring>
#include <exception>

typedef void (*atlas_step_progress)(void* ctx, const char* step, int percent);

namespace {

class Lines : public Message_ProgressIndicator {
public:
  Lines(atlas_step_progress cb, void* ctx, const char* step) : cb_(cb), ctx_(ctx), step_(step) {}

protected:
  void Show(const Message_ProgressScope&, const Standard_Boolean force) override {
    int pct = int(GetPosition() * 100.0);
    if (force || pct != last_) {
      last_ = pct;
      cb_(ctx_, step_, pct);
    }
  }

private:
  atlas_step_progress cb_;
  void* ctx_;
  const char* step_;
  int last_ = -1;
};

void fail(char* err, size_t len, const char* what) {
  if (len > 0) {
    std::snprintf(err, len, "%s", what);
  }
}

}  // namespace

extern "C" int atlas_step_to_glb(const char* in, const char* out, double deflection_mm, atlas_step_progress cb,
                                 void* ctx, char* err, size_t err_len) {
  try {
    Handle(TDocStd_Application) app = XCAFApp_Application::GetApplication();
    Handle(TDocStd_Document) doc;
    app->NewDocument("MDTV-XCAF", doc);
    STEPCAFControl_Reader reader;
    reader.SetNameMode(true);
    reader.SetColorMode(true);
    cb(ctx, "read", 0);
    if (reader.ReadFile(in) != IFSelect_RetDone) {
      fail(err, err_len, "the file is not a STEP file this reader can read");
      return 1;
    }
    cb(ctx, "read", 100);
    {
      Handle(Lines) p = new Lines(cb, ctx, "parts");
      if (!reader.Transfer(doc, p->Start())) {
        fail(err, err_len, "the STEP file has no shapes to read");
        return 1;
      }
    }
    Handle(XCAFDoc_ShapeTool) shapes = XCAFDoc_DocumentTool::ShapeTool(doc->Main());
    TDF_LabelSequence all;
    shapes->GetShapes(all);
    IMeshTools_Parameters mesh;
    mesh.Deflection = deflection_mm;
    mesh.Angle = 0.5;
    mesh.InParallel = true;
    int done = 0;
    for (int i = 1; i <= all.Length(); ++i) {
      TDF_Label label = all.Value(i);
      if (!shapes->IsAssembly(label)) {
        BRepMesh_IncrementalMesh(XCAFDoc_ShapeTool::GetShape(label), mesh);
      }
      int pct = int(100.0 * ++done / all.Length());
      cb(ctx, "mesh", pct);
    }
    RWGltf_CafWriter writer(out, true);
    writer.SetTransformationFormat(RWGltf_WriterTrsfFormat_Mat4);
    writer.SetMergeFaces(true);
    writer.SetParallel(true);
    writer.SetNodeNameFormat(RWMesh_NameFormat_ProductOrInstance);
    writer.ChangeCoordinateSystemConverter().SetInputLengthUnit(0.001);
    writer.ChangeCoordinateSystemConverter().SetOutputLengthUnit(1.0);
    writer.ChangeCoordinateSystemConverter().SetInputCoordinateSystem(RWMesh_CoordinateSystem_glTF);
    writer.ChangeCoordinateSystemConverter().SetOutputCoordinateSystem(RWMesh_CoordinateSystem_glTF);
    TColStd_IndexedDataMapOfStringString meta;
    {
      Handle(Lines) p = new Lines(cb, ctx, "write");
      if (!writer.Perform(doc, meta, p->Start())) {
        fail(err, err_len, "the model could not be written");
        return 1;
      }
    }
    return 0;
  } catch (const Standard_Failure& e) {
    fail(err, err_len, e.GetMessageString());
  } catch (const std::exception& e) {
    fail(err, err_len, e.what());
  } catch (...) {
    fail(err, err_len, "the STEP reader stopped on an error");
  }
  return 1;
}
