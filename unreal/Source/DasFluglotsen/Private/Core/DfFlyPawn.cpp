#include "Core/DfFlyPawn.h"
#include "Components/InputComponent.h"
#include "InputCoreTypes.h"
#include "GameFramework/FloatingPawnMovement.h"

ADfFlyPawn::ADfFlyPawn()
{
	SetActorEnableCollision(false);
}

void ADfFlyPawn::ApplySpeed()
{
	if (UFloatingPawnMovement* Move = Cast<UFloatingPawnMovement>(GetMovementComponent()))
	{
		Move->MaxSpeed = SpeedMetersPerSecond * 100.f;
		Move->Acceleration = Move->MaxSpeed * 4.f;
		Move->Deceleration = Move->MaxSpeed * 4.f;
	}
}

void ADfFlyPawn::BeginPlay()
{
	Super::BeginPlay();
	ApplySpeed();
}

void ADfFlyPawn::SetupPlayerInputComponent(UInputComponent* PlayerInputComponent)
{
	Super::SetupPlayerInputComponent(PlayerInputComponent); // WASD, mouse look, Q/E up/down come from ADefaultPawn
	PlayerInputComponent->BindKey(EKeys::MouseScrollUp, IE_Pressed, this, &ADfFlyPawn::SpeedUp);
	PlayerInputComponent->BindKey(EKeys::MouseScrollDown, IE_Pressed, this, &ADfFlyPawn::SpeedDown);
}

void ADfFlyPawn::SpeedUp() { SpeedMetersPerSecond = FMath::Min(SpeedMetersPerSecond * 1.5f, 3000.f); ApplySpeed(); }
void ADfFlyPawn::SpeedDown() { SpeedMetersPerSecond = FMath::Max(SpeedMetersPerSecond / 1.5f, 2.f); ApplySpeed(); }
