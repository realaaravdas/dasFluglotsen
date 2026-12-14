#include "Look/DfLookActor.h"
#include "Look/DfLookComponent.h"
#include "Components/SceneComponent.h"

ADfLookActor::ADfLookActor()
{
	PrimaryActorTick.bCanEverTick = false;
	USceneComponent* Root = CreateDefaultSubobject<USceneComponent>(TEXT("Root"));
	SetRootComponent(Root);
	Look = CreateDefaultSubobject<UDfLookComponent>(TEXT("Look"));
}
