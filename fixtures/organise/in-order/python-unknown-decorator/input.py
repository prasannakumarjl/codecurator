class Model(BaseModel):
    # Validators run in definition order: a class with a decorator Curator does not know is left as written.
    @field_validator("name")
    def check_name(cls, v):
        return v

    name: str
