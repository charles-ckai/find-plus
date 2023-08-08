using Microsoft.AspNetCore.Components;
using Microsoft.AspNetCore.Components.Rendering;
using System;
using System.Collections.Generic;
using System.Diagnostics.CodeAnalysis;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Pages
{
    public class AliveComponet : IComponent
    {
        private RenderHandle _renderHandle;
        private readonly RenderFragment _cachedRenderFragment;
        /// <summary>
        /// Gets or sets the type of the component to be rendered. The supplied type must
        /// implement <see cref="IComponent"/>.
        /// </summary>
        [Parameter]
        [DynamicallyAccessedMembers(DynamicallyAccessedMemberTypes.All)]
        [EditorRequired]
        public Type Type { get; set; } = default!;

       
        [Parameter]
        public IDictionary<string, object>? Parameters { get; set; }

        /// <summary>
        /// Gets rendered component instance.
        /// </summary>
        public object? Instance { get; private set; }
        public List<Object?> Instances { get; private set; } = new List<object?>();


        public AliveComponet()
        {
            _cachedRenderFragment = Render;

        }
        public void Attach(RenderHandle renderHandle)
        {
            _renderHandle = renderHandle;
        }

        /// <inheritdoc />
        [UnconditionalSuppressMessage("Trimming", "IL2072", Justification = "We expect that types used with AliveComponet will be defined in assemblies that don't get trimmed.")]
        public Task SetParametersAsync(ParameterView parameters)
        {
            // This manual parameter assignment logic will be marginally faster than calling
            // ComponentProperties.SetProperties.
            foreach (var entry in parameters)
            {
                if (entry.Name.Equals(nameof(Type), StringComparison.OrdinalIgnoreCase))
                {
                    Type = (Type)entry.Value;
                }
                else if (entry.Name.Equals(nameof(Parameters), StringComparison.OrdinalIgnoreCase))
                {
                    Parameters = (IDictionary<string, object>)entry.Value;
                }
                else
                {
                    throw new InvalidOperationException(
                        $"{nameof(AliveComponet)} does not accept a parameter with the name '{entry.Name}'. To pass parameters to the dynamically-rendered component, use the '{nameof(Parameters)}' parameter.");
                }
            }

            if (Type is null)
            {
                throw new InvalidOperationException($"{nameof(AliveComponet)} requires a non-null value for the parameter {nameof(Type)}.");
            }

            _renderHandle.Render(_cachedRenderFragment);
            return Task.CompletedTask;
        }

        void Render(RenderTreeBuilder builder)
        {

			builder.OpenComponent(0, Type);

            if (Parameters != null)
            {
                foreach (var entry in Parameters)
                {
                    builder.AddAttribute(1, entry.Key, entry.Value);
                }
            }

            builder.AddComponentReferenceCapture(2, component =>
            {
                Instance = component;
                Instances.Add(component);
            });

            builder.CloseComponent();
        }
    }
}
