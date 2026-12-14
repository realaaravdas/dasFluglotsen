#include "UI/SDfRadarScope.h"

#include "UI/DfUiHost.h"
#include "UI/DfUiStyle.h"
#include "UI/Logic/UiRadar.h"

#include "Framework/Application/SlateApplication.h"
#include "Input/CursorReply.h"
#include "Rendering/DrawElements.h"
#include "Styling/SlateTypes.h"

#include <algorithm>
#include <cmath>

using namespace DfUi;

namespace
{
	constexpr float kPi = 3.14159265f;
}

void SDfRadarScope::Construct(const FArguments& InArgs)
{
	Host = InArgs._Host;
	SetClipping(EWidgetClipping::ClipToBounds);
	Scratch.Reserve(64);
}

void SDfRadarScope::RebuildGeometry(const dfl::AirportDef& Airport)
{
	GeometryIcao = S(Airport.icao);
	Segments.clear();
	Labels.clear();
	NodeSpots.clear();

	std::vector<std::pair<std::string, dfl::Vec2>> Pos;
	Pos.reserve(Airport.taxi_nodes.size());
	auto Find = [&](const std::string& Id, dfl::Vec2& Out) -> bool
	{
		for (const auto& P : Pos) { if (P.first == Id) { Out = P.second; return true; } }
		return false;
	};
	for (const dfl::TaxiNodeDef& N : Airport.taxi_nodes)
	{
		Pos.emplace_back(N.id, N.pos);
		if (N.kind != dfl::TaxiNodeKind::Taxi && N.kind != dfl::TaxiNodeKind::RunwayEnd)
		{
			FNodeSpot Spot; Spot.P = N.pos; Spot.Id = S(N.id); Spot.Kind = N.kind; NodeSpots.push_back(Spot);
		}
	}
	// O(E * N) once per airport load: fine (a few hundred edges, a few hundred nodes).
	for (const dfl::TaxiEdgeDef& E : Airport.taxi_edges)
	{
		FSeg Seg;
		if (!Find(E.from, Seg.A) || !Find(E.to, Seg.B)) { continue; }
		Seg.Label = E.taxiway;
		Seg.Len = std::sqrt((Seg.A.x - Seg.B.x) * (Seg.A.x - Seg.B.x) + (Seg.A.z - Seg.B.z) * (Seg.A.z - Seg.B.z));
		Segments.push_back(Seg);
	}
	// Label candidates: longest edges first, at least 250 m apart from an accepted label with the same text.
	std::vector<const FSeg*> Order;
	for (const FSeg& Seg : Segments) { if (!Seg.Label.empty()) { Order.push_back(&Seg); } }
	std::sort(Order.begin(), Order.end(), [](const FSeg* A, const FSeg* B) { return A->Len > B->Len; });
	for (const FSeg* Seg : Order)
	{
		FLabelSpot Spot;
		Spot.P.x = (Seg->A.x + Seg->B.x) * 0.5f; Spot.P.z = (Seg->A.z + Seg->B.z) * 0.5f;
		Spot.Text = S(Seg->Label); Spot.Len = Seg->Len;
		bool bClose = false;
		for (const FLabelSpot& Other : Labels)
		{
			if (Other.Text != Spot.Text) { continue; }
			const float Dx = Other.P.x - Spot.P.x, Dz = Other.P.z - Spot.P.z;
			if (Dx * Dx + Dz * Dz < 250.f * 250.f) { bClose = true; break; }
		}
		if (!bClose) { Labels.push_back(Spot); }
	}
	if (Host) { Host->View.need_fit = true; }
}

void SDfRadarScope::ApplyFocusRequest(const FVector2f& Size) const
{
	if (!Host || !Host->Sim) { return; }
	dfl_ui::RadarView& V = Host->View;
	V.width_px = Size.X; V.height_px = Size.Y;
	const dfl::AirportDef& Ap = Host->Sim->airport();
	EDfRadarFocus Focus = Host->RadarFocus;
	if (V.need_fit) { Focus = EDfRadarFocus::Fit; }
	switch (Focus)
	{
	case EDfRadarFocus::Fit:
	{
		dfl::Vec2 Mn, Mx;
		if (dfl_ui::airport_bounds(Ap, Mn, Mx)) { V.fit_to(Mn, Mx); }
		break;
	}
	case EDfRadarFocus::Tower:
	{
		for (const dfl::TowerDef& T : Ap.towers)
		{
			if (T.is_primary || &T == &Ap.towers.back()) { dfl::Vec2 C; C.x = T.pos.x; C.z = T.pos.z; V.centre_on(C); if (T.is_primary) { break; } }
		}
		break;
	}
	case EDfRadarFocus::Selected:
	{
		if (const dfl::Aircraft* A = Host->Sim->find(Host->SelectedId)) { dfl::Vec2 C; C.x = A->pos.x; C.z = A->pos.z; V.centre_on(C); }
		break;
	}
	case EDfRadarFocus::AllTraffic:
	{
		dfl::Vec2 Mn, Mx;
		if (dfl_ui::aircraft_bounds(Host->Sim->aircraft(), Mn, Mx))
		{
			const float Fit = V.fit_zoom;
			V.fit_to(Mn, Mx, 0.8f);
			V.fit_zoom = Fit;
			V.zoom = std::min(std::max(V.zoom, V.min_zoom()), V.max_zoom());
		}
		break;
	}
	default: break;
	}
	Host->RadarFocus = EDfRadarFocus::None;
}

int32 SDfRadarScope::OnPaint(const FPaintArgs& Args, const FGeometry& AllottedGeometry, const FSlateRect& MyCullingRect,
	FSlateWindowElementList& OutDrawElements, int32 LayerId, const FWidgetStyle& InWidgetStyle, bool bParentEnabled) const
{
	const FVector2f Size = FVector2f(AllottedGeometry.GetLocalSize());
	const FPaintGeometry PG = AllottedGeometry.ToPaintGeometry();
	const FStyleSet& St = FStyleSet::Get();
	int32 Layer = LayerId;

	FSlateDrawElement::MakeBox(OutDrawElements, Layer, PG, &St.Flat, ESlateDrawEffect::None, Rgb8(5, 13, 12));

	dfl::Simulation* Sim = Host ? Host->Sim : nullptr;
	const FSlateFontInfo F10 = Font(10), F11 = Font(11, true), F12 = Font(12, true);

	auto DrawText = [&](const FVector2f& P, const FString& T, const FSlateFontInfo& F, const FLinearColor& C)
	{
		const FPaintGeometry TG = AllottedGeometry.ToPaintGeometry(FVector2f(320.f, 24.f), FSlateLayoutTransform(P));
		FSlateDrawElement::MakeText(OutDrawElements, Layer, TG, T, F, ESlateDrawEffect::None, C);
	};

	if (!Sim || Host->Screen != EDfUiScreen::Playing)
	{
		DrawText(FVector2f(Size.X * 0.5f - 50.f, Size.Y * 0.5f), TEXT("NO RADAR DATA"), F12, TextMute());
		return Layer + 1;
	}

	ApplyFocusRequest(Size);
	const dfl_ui::RadarView& V = Host->View;
	const dfl::AirportDef& Ap = Sim->airport();
	const float Z = V.zoom;

	auto ToLocal = [&](const dfl::Vec2& W) -> FVector2f { const dfl_ui::Pt P = V.world_to_screen(W); return FVector2f(P.x, P.y); };
	auto DrawLine = [&](const FVector2f& A, const FVector2f& B, const FLinearColor& C, float Th)
	{
		Scratch.Reset();
		Scratch.Add(A); Scratch.Add(B);
		FSlateDrawElement::MakeLines(OutDrawElements, Layer, PG, Scratch, ESlateDrawEffect::None, C, true, Th);
	};
	auto DrawCircle = [&](const FVector2f& C, float R, const FLinearColor& Col, float Th)
	{
		Scratch.Reset();
		const int32 N = 32;
		for (int32 i = 0; i <= N; ++i)
		{
			const float A = (float)i / (float)N * 2.f * kPi;
			Scratch.Add(FVector2f(C.X + std::cos(A) * R, C.Y + std::sin(A) * R));
		}
		FSlateDrawElement::MakeLines(OutDrawElements, Layer, PG, Scratch, ESlateDrawEffect::None, Col, true, Th);
	};
	auto Inside = [&](const FVector2f& P, float Margin) { return P.X > -Margin && P.Y > -Margin && P.X < Size.X + Margin && P.Y < Size.Y + Margin; };

	// ---- range rings around the tower (or the airport centre)
	++Layer;
	if (bShowRings)
	{
		dfl::Vec2 Centre;
		if (!Ap.towers.empty()) { Centre.x = Ap.towers[0].pos.x; Centre.z = Ap.towers[0].pos.z; }
		const FVector2f C = ToLocal(Centre);
		for (int32 Km = 1; Km <= 8; ++Km)
		{
			const float R = (float)Km * 1000.f * Z;
			if (R < 24.f || R > 6000.f) { continue; }
			DrawCircle(C, R, FLinearColor(0.20f, 0.45f, 0.40f, 0.25f), 1.f);
			if (R < Size.X) { DrawText(FVector2f(C.X + R + 3.f, C.Y - 12.f), FString::Printf(TEXT("%d km"), Km), F10, FLinearColor(0.3f, 0.6f, 0.55f, 0.6f)); }
		}
	}

	// ---- taxiways
	++Layer;
	{
		const float Th = std::min(std::max(23.f * Z, 1.6f), 24.f);
		const FLinearColor TwyCol(0.22f, 0.26f, 0.30f, 1.f);
		for (const FSeg& Seg : Segments)
		{
			const FVector2f A = ToLocal(Seg.A), B = ToLocal(Seg.B);
			if (!Inside(A, 200.f) && !Inside(B, 200.f)) { continue; }
			DrawLine(A, B, TwyCol, Th);
		}
	}

	// ---- runways
	++Layer;
	for (const dfl::RunwayDef& R : Ap.runways)
	{
		dfl::Vec2 WA, WB;
		dfl_ui::runway_ends(R, WA, WB);
		const FVector2f A = ToLocal(WA), B = ToLocal(WB);
		const float WidthPx = std::min(std::max(R.width_m * Z, 5.f), 200.f);
		DrawLine(A, B, FLinearColor(0.30f, 0.33f, 0.38f, 1.f), WidthPx);
		const FVector2f D = B - A;
		const float LenPx = D.Size();
		if (LenPx > 1.f && WidthPx >= 7.f)
		{
			const FVector2f U = D / LenPx;
			const float Dash = 14.f, Gap = 12.f;
			const int32 Count = std::min((int32)(LenPx / (Dash + Gap)), 250);
			for (int32 i = 0; i < Count; ++i)
			{
				const float S0 = 14.f + (float)i * (Dash + Gap);
				if (S0 + Dash > LenPx - 14.f) { break; }
				DrawLine(A + U * S0, A + U * (S0 + Dash), FLinearColor(0.85f, 0.88f, 0.9f, 0.75f), 1.2f);
			}
		}
		if (LenPx > 1.f)
		{
			const FVector2f U = D / LenPx;
			DrawText(A - U * 26.f - FVector2f(14.f, 8.f), S(R.designator_a), F12, TextCol());
			DrawText(B + U * 26.f - FVector2f(14.f, 8.f), S(R.designator_b), F12, TextCol());
		}
	}

	// ---- taxiway names, gates, hold-short points
	++Layer;
	if (bShowTaxiwayNames)
	{
		for (const FLabelSpot& L : Labels)
		{
			if (L.Len * Z < 55.f) { continue; }
			const FVector2f P = ToLocal(L.P);
			if (!Inside(P, 20.f)) { continue; }
			DrawText(P - FVector2f(4.f, 7.f), L.Text, F11, FLinearColor(0.85f, 0.80f, 0.45f, 0.95f));
		}
	}
	for (const FNodeSpot& N : NodeSpots)
	{
		const FVector2f P = ToLocal(N.P);
		if (!Inside(P, 10.f)) { continue; }
		switch (N.Kind)
		{
		case dfl::TaxiNodeKind::HoldShort:
			DrawLine(P - FVector2f(5.f, 0.f), P + FVector2f(5.f, 0.f), Amber(), 2.f);
			DrawLine(P - FVector2f(5.f, 3.f), P + FVector2f(5.f, -3.f), Amber(), 1.f);
			break;
		case dfl::TaxiNodeKind::DeIcePad:
			DrawCircle(P, 4.f, Purple(), 1.5f);
			break;
		default:
			if (bShowGates && Z > 0.12f)
			{
				DrawLine(P - FVector2f(2.5f, 0.f), P + FVector2f(2.5f, 0.f), FLinearColor(0.5f, 0.6f, 0.7f, 0.9f), 5.f);
				if (Z > 0.35f) { DrawText(P + FVector2f(5.f, -7.f), N.Id, F10, FLinearColor(0.55f, 0.65f, 0.75f, 0.9f)); }
			}
			break;
		}
	}
	for (const dfl::TowerDef& T : Ap.towers)
	{
		dfl::Vec2 W; W.x = T.pos.x; W.z = T.pos.z;
		const FVector2f P = ToLocal(W);
		if (!Inside(P, 20.f)) { continue; }
		DrawCircle(P, 5.f, Cyan(), 1.5f);
		DrawText(P + FVector2f(8.f, -7.f), TEXT("TWR"), F10, Cyan());
	}

	// ---- route builder overlay
	++Layer;
	const dfl_ui::RouteDraft& Rt = Host->Route;
	if (Rt.active)
	{
		auto NodeLocal = [&](const std::string& Id, FVector2f& Out) -> bool
		{
			dfl::Vec2 W;
			if (!Sim->node_pos(Id, W)) { return false; }
			Out = ToLocal(W); return true;
		};
		FVector2f Prev, Cur;
		bool bHavePrev = false;
		for (const std::string& Id : Rt.nodes)
		{
			if (!NodeLocal(Id, Cur)) { continue; }
			if (bHavePrev) { DrawLine(Prev, Cur, WithAlpha(Cyan(), 0.9f), 4.f); }
			DrawCircle(Cur, 4.f, Cyan(), 2.f);
			Prev = Cur; bHavePrev = true;
		}
		bHavePrev = false;
		for (const std::string& Id : Rt.preview)
		{
			if (!NodeLocal(Id, Cur)) { continue; }
			if (bHavePrev) { DrawLine(Prev, Cur, WithAlpha(Cyan(), 0.45f), 3.f); }
			Prev = Cur; bHavePrev = true;
		}
		if (!Rt.hold_short.empty() && NodeLocal(Rt.hold_short, Cur))
		{
			DrawCircle(Cur, 8.f, Amber(), 2.f);
			DrawText(Cur + FVector2f(10.f, -7.f), TEXT("HOLD"), F10, Amber());
		}
		if (!Rt.nodes.empty())
		{
			const std::vector<std::string> Next = Sim->neighbors(Rt.nodes.back());
			for (const std::string& N : Next)
			{
				if (std::find(Rt.nodes.begin(), Rt.nodes.end(), N) != Rt.nodes.end()) { continue; }
				if (!NodeLocal(N, Cur)) { continue; }
				DrawCircle(Cur, 7.f, WithAlpha(Green(), 0.9f), 2.f);
				const std::string Lbl = Sim->edge_label(Rt.nodes.back(), N);
				if (!Lbl.empty()) { DrawText(Cur + FVector2f(9.f, -16.f), S(Lbl), F11, Green()); }
			}
		}
		if (const dfl::Aircraft* Ac = Sim->find(Rt.ac_id))
		{
			if (!Ac->assigned_gate_id.empty() && NodeLocal(Ac->assigned_gate_id, Cur))
			{
				DrawCircle(Cur, 9.f, Purple(), 2.f);
				DrawText(Cur + FVector2f(11.f, -7.f), TEXT("DEST ") + S(Ac->assigned_gate_id), F10, Purple());
			}
		}
		if (!HoverNode.IsEmpty() && NodeLocal(Std(HoverNode), Cur)) { DrawCircle(Cur, 10.f, FLinearColor::White, 1.5f); }
	}

	// ---- aircraft
	++Layer;
	{
		const bool bZoomedOut = Z < 0.5f * V.fit_zoom;
		for (const dfl::Aircraft& A : Sim->aircraft())
		{
			if (A.phase == dfl::FlightPhase::Departed) { continue; }
			dfl::Vec2 W; W.x = A.pos.x; W.z = A.pos.z;
			const FVector2f P = ToLocal(W);
			if (!Inside(P, 120.f)) { continue; }
			const dfl_ui::Status Stat = dfl_ui::status_of(A);
			const bool bSel = A.id == Host->SelectedId;
			const bool bEmergency = A.emergency != dfl::EmergencyKind::None;
			if (bZoomedOut && !Stat.waiting && !bSel && !bEmergency) { DrawCircle(P, 2.f, TextDim(), 2.f); continue; }

			FLinearColor Col = dfl_ui::is_airborne(A.phase) ? FLinearColor(0.75f, 0.9f, 1.f, 1.f) : SevColor(Stat.sev);
			if (bEmergency || Stat.sev == dfl_ui::Sev::Alert) { Col = Red(); }
			else if (Stat.sev == dfl_ui::Sev::Wait) { Col = Amber(); }
			const float L = std::min(std::max(18.f * Z, 6.5f), 90.f);
			const float Rad = A.heading_deg * kPi / 180.f;
			const FVector2f Dir(std::sin(Rad), -std::cos(Rad));
			const FVector2f Perp(-Dir.Y, Dir.X);
			DrawLine(P + Dir * L, P - Dir * (L * 0.8f), Col, 2.5f);
			DrawLine(P - Perp * (L * 0.75f) - Dir * (L * 0.1f), P + Perp * (L * 0.75f) - Dir * (L * 0.1f), Col, 2.5f);
			DrawLine(P - Dir * (L * 0.8f) - Perp * (L * 0.35f), P - Dir * (L * 0.8f) + Perp * (L * 0.35f), Col, 2.f);
			if (bSel) { DrawCircle(P, L + 6.f, Cyan(), 1.5f); }

			const FVector2f TagPos = P + FVector2f(L + 10.f, -L - 4.f);
			DrawLine(P + FVector2f(L * 0.7f, -L * 0.7f), TagPos, WithAlpha(Col, 0.5f), 1.f);
			const std::string& Cs = A.radio_callsign.empty() ? A.callsign : A.radio_callsign;
			DrawText(TagPos, S(Cs), F11, bSel ? Cyan() : TextCol());
			DrawText(TagPos + FVector2f(0.f, 13.f), S(Stat.short_text), F10, Col);
			DrawText(TagPos + FVector2f(0.f, 25.f), S(dfl_ui::tag_line_alt_spd(A)), F10, TextDim());
		}
	}

	// ---- north arrow, zoom readout
	++Layer;
	{
		const FVector2f C(Size.X - 28.f, 30.f);
		DrawLine(C + FVector2f(0.f, 14.f), C - FVector2f(0.f, 14.f), TextDim(), 1.5f);
		DrawLine(C - FVector2f(0.f, 14.f), C - FVector2f(4.f, 7.f), TextDim(), 1.5f);
		DrawLine(C - FVector2f(0.f, 14.f), C - FVector2f(-4.f, 7.f), TextDim(), 1.5f);
		DrawText(C + FVector2f(-4.f, -32.f), TEXT("N"), F11, TextDim());
		DrawText(FVector2f(Size.X - 70.f, Size.Y - 20.f), FString::Printf(TEXT("ZOOM %.1fx"), V.fit_zoom > 0.f ? V.zoom / V.fit_zoom : 1.f), F10, TextMute());
	}
	return Layer + 1;
}

// ------------------------------------------------------------------ mouse
FReply SDfRadarScope::OnMouseButtonDown(const FGeometry& MyGeometry, const FPointerEvent& MouseEvent)
{
	const FKey Button = MouseEvent.GetEffectingButton();
	const FVector2f Local = FVector2f(MyGeometry.AbsoluteToLocal(MouseEvent.GetScreenSpacePosition()));
	if (Button == EKeys::RightMouseButton)
	{
		if (Host && Host->Route.active) { Host->Route.undo(); return FReply::Handled(); }
		return FReply::Unhandled();
	}
	if (Button == EKeys::LeftMouseButton || Button == EKeys::MiddleMouseButton)
	{
		bPressed = true; bDragged = false; DownPos = Local; LastPos = Local;
		return FReply::Handled().CaptureMouse(SharedThis(this));
	}
	return FReply::Unhandled();
}

FReply SDfRadarScope::OnMouseMove(const FGeometry& MyGeometry, const FPointerEvent& MouseEvent)
{
	if (!Host) { return FReply::Unhandled(); }
	const FVector2f Local = FVector2f(MyGeometry.AbsoluteToLocal(MouseEvent.GetScreenSpacePosition()));
	if (bPressed)
	{
		if (!bDragged && (Local - DownPos).Size() > 4.f) { bDragged = true; }
		if (bDragged)
		{
			Host->View.pan_pixels(Local.X - LastPos.X, Local.Y - LastPos.Y);
			Host->RadarFocus = EDfRadarFocus::None;
		}
		LastPos = Local;
		return FReply::Handled();
	}
	LastPos = Local;
	if (Host->Route.active && Host->Sim)
	{
		const dfl_ui::Pt P{ Local.X, Local.Y };
		const std::string Node = dfl_ui::pick_node(Host->View, Host->Sim->airport(), P, 14.f);
		HoverNode = S(Node);
		const dfl_ui::SimTaxiGraph G(*Host->Sim);
		Host->Route.hover(G, Node);
	}
	else
	{
		HoverNode.Empty();
	}
	return FReply::Unhandled();
}

FReply SDfRadarScope::OnMouseButtonUp(const FGeometry& MyGeometry, const FPointerEvent& MouseEvent)
{
	const FKey Button = MouseEvent.GetEffectingButton();
	if (!bPressed || (Button != EKeys::LeftMouseButton && Button != EKeys::MiddleMouseButton)) { return FReply::Unhandled(); }
	const FVector2f Local = FVector2f(MyGeometry.AbsoluteToLocal(MouseEvent.GetScreenSpacePosition()));
	const bool bWasDrag = bDragged;
	bPressed = false; bDragged = false;
	if (!bWasDrag && Button == EKeys::LeftMouseButton) { HandleClick(Local); }
	return FReply::Handled().ReleaseMouseCapture();
}

void SDfRadarScope::HandleClick(const FVector2f& Local)
{
	if (!Host || !Host->Sim) { return; }
	const dfl_ui::Pt P{ Local.X, Local.Y };
	if (Host->Route.active)
	{
		const std::string Node = dfl_ui::pick_node(Host->View, Host->Sim->airport(), P, 14.f);
		if (!Node.empty())
		{
			const dfl_ui::SimTaxiGraph G(*Host->Sim);
			Host->Route.click_node(G, Node);
			return;
		}
	}
	const uint32 Id = dfl_ui::pick_aircraft(Host->View, Host->Sim->aircraft(), P, Host->Route.active ? 22.f : 24.f);
	if (Id != 0) { Host->SelectAircraft(Id); }
}

FReply SDfRadarScope::OnMouseWheel(const FGeometry& MyGeometry, const FPointerEvent& MouseEvent)
{
	if (!Host) { return FReply::Unhandled(); }
	const FVector2f Local = FVector2f(MyGeometry.AbsoluteToLocal(MouseEvent.GetScreenSpacePosition()));
	Host->View.zoom_about(dfl_ui::Pt{ Local.X, Local.Y }, MouseEvent.GetWheelDelta());
	return FReply::Handled();
}

FCursorReply SDfRadarScope::OnCursorQuery(const FGeometry& MyGeometry, const FPointerEvent& CursorEvent) const
{
	if (bPressed && bDragged) { return FCursorReply::Cursor(EMouseCursor::GrabHandClosed); }
	if (Host && Host->Route.active && !HoverNode.IsEmpty()) { return FCursorReply::Cursor(EMouseCursor::Hand); }
	return FCursorReply::Cursor(EMouseCursor::Crosshairs);
}
